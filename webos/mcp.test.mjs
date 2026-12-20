import test from 'node:test';
import assert from 'node:assert/strict';
import {editor,deckcraftServer} from './mcp.mjs';

function setup(){
  const state={documentId:'1',resourceId:'draft:1',binding:'a',revision:'2',generation:0};
  const ctrl=new AbortController(), grants=new WeakSet(), calls=[], labels=[];
  let held=false,during;
  const instance=editor({generation:()=>state.generation,read:async()=>({...state}),
    authorize:async candidate=>{during?.();return grants.delete(candidate);},
    holdStep:()=>{assert.equal(held,false);held=true;return {settled:Promise.resolve(),release:()=>{held=false;}};},
    mark:(owner,text)=>labels.push(text),release:()=>labels.push('released'),
    issue:async(owner,call,before,check)=>{
      check();
      calls.push(call.name);
      return {content:[],isError:false,cursor:call.name==='pointer'?{slide:1,shapes:[3]}:null};
    }});
  const opened=instance.openWriter(ctrl.signal,()=>true,()=>{});
  const token=()=>{const t={};grants.add(t);return t;};
  const call=async(name,args={},candidate=token())=>(await opened).write('deckcraft-mcp',{name,arguments:args},candidate,()=>{});
  return {call,ctrl,state,calls,labels,token,intercept:fn=>{during=fn;}};
}

test('a keyboard action retires an agent gesture until a fresh read',async()=>{
  const f=setup(),click={events:[{kind:'down',x:13,y:4},{kind:'up',x:13,y:4}]};
  await f.call('inspect_document');
  f.state.generation++;
  assert.equal((await f.call('pointer',click)).applied,false);
  assert.deepEqual(f.calls,['inspect_document']);
  await f.call('call_app',{method:'ui.inspect'});
  await f.call('pointer',click);
  assert.ok(f.labels.includes('Agent using its own cursor'));
  assert.ok(f.labels.includes('Agent on slide 2 · shapes 3'));
  f.ctrl.abort();
  assert.equal(f.labels.at(-1),'released');
  await assert.rejects(f.call('pointer',click));
});

test('duplicate grants, document replacement and input during admission stop before dispatch',async()=>{
  const f=setup(),token=f.token();
  await f.call('inspect_document',{},token);
  await assert.rejects(f.call('inspect_document',{},token));
  f.state.revision='3';
  assert.equal((await f.call('add_slide',{title:'Bad timing'})).applied,false);
  await f.call('inspect_document');
  f.intercept(()=>{f.state.generation++;});
  await assert.rejects(f.call('type_text',{text:'Cancelled'}));
  f.intercept(null);f.state.documentId='2';
  await assert.rejects(f.call('inspect_document'));
  assert.deepEqual(f.calls,['inspect_document','inspect_document']);
});

test('unlinked commands, incomplete gestures and unintended file writes stay out of the frame',async()=>{
  const f=setup();
  for(const [name,args] of [
    ['run_command',{command:'host.prepareSave',params:{path:'Elsewhere.pptx'}}],
    ['run_command',{command:'slide.notes',params:{index:1,text:'old'}}],
    ['batch',{commands:[{command:'edit.undo',params:{}}]}],
    ['call_app',{method:'engine.execute',params:{command:'file.new'}}],
    ['pointer',{events:[{kind:'down',x:2,y:3}]}],
    ['key',{key:'Tab',mods:{cmd:true}}],
    ['insert_picture',{path:'/workspace/Other.png'}],
    ['save_presentation',{path:'/workspace/../Other.pptx'}],
    ['export',{path:'/workspace/Other.pptx',slide:0}],
    ['insert_table',{rows:700,cols:400}]
  ])await assert.rejects(f.call(name,args));
  assert.equal(f.calls.length,0);
});

test('refresh adopts only the rotated link for the very same presentation',async()=>{
  let target={app:'deckcraft',window:'3',path:'Talks/A.pptx',link:'one'};
  const api={state:()=>({linked:target}),async deckcraft(link){
    target={...target,link:'two',window:link==='one'?'3':'4'};
    return {applied:false,link:target.link};
  }};
  const dispatch=deckcraftServer((_,fn)=>fn,[],api);
  const signal=new AbortController().signal;
  assert.equal((await dispatch('add_slide',{},'one',signal)).link,'two');
  assert.equal((await dispatch('add_slide',{},'two',signal)).link,null);
});
