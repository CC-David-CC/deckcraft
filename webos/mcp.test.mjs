import test from 'node:test';
import assert from 'node:assert/strict';
import {editor,deckcraftServer,confirmedAutosave} from './mcp.mjs';

function setup(confirmSaved,resourceId='draft:1'){
  const state={documentId:'1',resourceId,binding:'a',revision:'2',generation:0};
  const ctrl=new AbortController(), grants=new WeakSet(), calls=[], labels=[];
  let held=false,during;
  const instance=editor({confirmSaved,generation:()=>state.generation,read:async()=>({...state}),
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

test('confirmed AutoSave covers only its document, editor and pair of versions',()=>{
  const previous={instanceId:'app',sessionId:'session',documentId:'1',resourceId:'a.pptx',generation:2,revision:'7',binding:'first'};
  const current={...previous,revision:'8',binding:'next'};
  const receipt={documentId:'1',path:'a.pptx',revision:'7',committed:true,sha256:'a'.repeat(64),acceptedRevision:'accepted'};
  const proof={receipt,binding:'next',prior:'first',generation:2,revision:'8'};
  assert.equal(confirmedAutosave(proof,previous,current),true);
  assert.equal(confirmedAutosave(proof,current,current),true);
  assert.equal(confirmedAutosave(null,previous,current),false);
  for(const key of Object.keys(previous)){
    assert.equal(confirmedAutosave(proof,{...previous,[key]:'changed'},current),false,key);
    assert.equal(confirmedAutosave(proof,previous,{...current,[key]:'changed'}),false,key);
  }
  for(const value of [{committed:false},{sha256:null},{acceptedRevision:null},{path:'copy.pptx'}]){
    assert.equal(confirmedAutosave({...proof,receipt:{...receipt,...value}},previous,current),false);
  }
});

test('a delayed same-file Save can acknowledge one verified AutoSave without writing again',async()=>{
  let receipt=false;
  const f=setup(async (previous,current,active)=>{active();return receipt;},'Documents/A.pptx');
  await f.call('inspect_document');
  f.state.binding='committed';
  receipt=true;
  const t=f.token();
  const out=await f.call('save_presentation',{},t);
  assert.equal(out.status,'saved');
  assert.equal(out.savedPath,f.state.resourceId);
  assert.deepEqual(JSON.parse(out.content[0].text),{saved:true,path:'/workspace/Documents/A.pptx'});
  assert.deepEqual(f.calls,['inspect_document']);
  await assert.rejects(f.call('save_presentation',{},t));
  await f.call('save_presentation',{path:'/workspace/Documents/B.pptx'});
  assert.deepEqual(f.calls,['inspect_document','save_presentation']);
  f.state.binding='unverified';
  receipt=false;
  assert.equal((await f.call('save_presentation',{})).applied,false);
  assert.deepEqual(f.calls,['inspect_document','save_presentation']);
});

test('a generation change during the verified read cannot confirm a Save',async()=>{
  const f=setup(async()=>{f.state.generation++;return true;},'Documents/A.pptx');
  await f.call('inspect_document');
  await assert.rejects(f.call('save_presentation',{}));
  assert.deepEqual(f.calls,['inspect_document']);
});
