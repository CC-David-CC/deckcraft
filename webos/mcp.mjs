/** Native names and schemas come from the build's generated Rust catalog. */
const result=(value,isError=false)=>({content:[{type:'text',text:isError?value:JSON.stringify(value)}],isError});
const blocked=()=>({result:result('Check the linked DeckCraft presentation, read its current state and try again.',true)});
const pathOk=(path,suffix)=>typeof path==='string'&&path.startsWith('/workspace/')&&path.toLowerCase().endsWith(suffix)&&
  path.length<=2048&&path.slice(11).split('/').every(p=>p&&p.length<=255&&!p.startsWith('.')&&!/[\u0000-\u001f\u007f\\]/.test(p));

export function deckcraftServer(appServer,tools,api){
  return appServer(tools,async(name,args,link,signal,request)=>{
    const current=api.state().linked;
    if(name==='agent_folders')return {result:result({read_folder:'/workspace',write_folder:'/workspace'})};
    if(name==='new_presentation'||name==='open_presentation'){
      if(current||name==='open_presentation'&&!pathOk(args.path,'.pptx'))return blocked();
      const w=await api.open(name==='new_presentation'?'deckcraft':args.path,signal);
      signal.throwIfAborted();
      if(w.app!=='deckcraft'||!w.next||api.state().linked)return blocked();
      const next=await api.share(w.window,signal), linked=api.state().linked;
      if(!linked||next.link!==linked.link||linked.window!==w.window||linked.app!=='deckcraft')return blocked();
      return {link:linked.link,result:result({linked:true,path:linked.path?.toLowerCase().endsWith('.pptx')?'/workspace/'+linked.path:null})};
    }
    if(!link||current?.app!=='deckcraft'||current.link!==link)return blocked();
    const answer=await api.deckcraft(link,name,args,signal,request);
    if(answer.applied===false){
      // A stale write rotates the existing writer's link. Never adopt another window.
      const now=api.state().linked;
      return {...blocked(),link:answer.link&&answer.link===now?.link&&now.app===current.app&&
        now.window===current.window&&now.path===current.path?now.link:null};
    }
    if(!Array.isArray(answer.content))throw Error('Unconfirmed result.');
    return {result:{content:answer.content,isError:answer.isError===true},
      ...(answer.status==='saved'&&api.state().linked?.link!==link?{link:null}:{})};
  });
}

function requireValue(ok){if(!ok)throw Error('Check the linked presentation, selection and arguments.');}
const inputTools=new Set(['pointer','select_tool','key','type_text']);
const readTools=new Set(['inspect_document','inspect_slide','call_app']);
const string=v=>typeof v==='string'&&v.isWellFormed()&&v.length<=8192&&!/[\u0000-\u0008\u000b-\u001f\u007f]/.test(v);
const index=v=>Number.isSafeInteger(v)&&v>=0&&v<1000000;
const id=v=>Number.isSafeInteger(v)&&v>0&&v<=0xffffffff;
function validate(name,a){
  requireValue(a&&typeof a==='object'&&!Array.isArray(a)&&JSON.stringify(a).length<30000);
  const only=(...keys)=>requireValue(Object.keys(a).every(k=>keys.includes(k)));
  const noExtra=(o,keys)=>o&&typeof o==='object'&&!Array.isArray(o)&&Object.keys(o).every(k=>keys.includes(k));
  const geometry=()=>requireValue(['x','y','w','h'].every(k=>a[k]===undefined||
    Number.isFinite(a[k])&&Math.abs(a[k])<10000&&(!['w','h'].includes(k)||a[k]>0)));
  const texts=(...keys)=>requireValue(keys.every(k=>a[k]===undefined||string(a[k])));
  switch(name){
    case 'run_command':{
      only('command','params');
      const p=a.params??{};
      if(a.command==='slide.notes')requireValue(noExtra(p,['slideId','text'])&&id(p.slideId)&&string(p.text));
      else requireValue(['edit.undo','edit.redo'].includes(a.command)&&noExtra(p,[]));
      break;
    }
    case 'call_app':only('method','params');requireValue(a.method==='ui.inspect'&&noExtra(a.params??{},[]));break;
    case 'batch':only('commands','keepGoing');requireValue(Array.isArray(a.commands)&&a.commands.length>0&&a.commands.length<=8&&
      a.commands.every(c=>noExtra(c,['command','params'])&&c.command==='slide.inspect'&&noExtra(c.params,['index'])&&index(c.params.index)));break;
    case 'inspect_document':case 'screenshot':only();break;
    case 'inspect_slide':case 'go_to_slide':only('index');requireValue(index(a.index)||name==='inspect_slide'&&a.index===undefined);break;
    case 'list_commands':only('filter');texts('filter');break;
    case 'add_slide':only('title','body','layout');texts('title','body','layout');break;
    case 'set_text':only('id','text');requireValue(id(a.id)&&string(a.text));break;
    case 'undo_human_edit':only('editId');requireValue(typeof a.editId==='string'&&/^[0-9]{1,20}-[0-9]{1,20}-[0-9]{1,10}$/.test(a.editId));break;
    case 'select':{
      only('ids','range');requireValue(Array.isArray(a.ids)&&a.ids.length<=128&&a.ids.every(id));
      if(a.range!==undefined){
        const pair=v=>Array.isArray(v)&&v.length===2&&v.every(n=>Number.isSafeInteger(n)&&n>=0);
        requireValue(a.ids.length===1&&noExtra(a.range,['anchor','caret','cell'])&&pair(a.range.anchor)&&pair(a.range.caret)&&(a.range.cell===undefined||pair(a.range.cell)));
      }
      break;
    }
    case 'save_presentation':only('path');requireValue(a.path===undefined||pathOk(a.path,'.pptx'));break;
    case 'export':only('path','slide','format');requireValue(pathOk(a.path,'.png')&&index(a.slide)&&(!a.format||a.format==='png'));break;
    case 'render_slide':only('slide','scale');requireValue(index(a.slide)&&(a.scale===undefined||Number.isFinite(a.scale)&&a.scale>=0.1&&a.scale<=2));break;
    case 'add_shape':only('x','y','w','h','preset','text','fill','line');geometry();texts('preset','text','fill','line');break;
    case 'add_text_box':only('x','y','w','h','text','size','color','align');geometry();texts('text','color','align');requireValue(a.size===undefined||a.size>0&&a.size<=512);break;
    case 'insert_picture':only('x','y','w','h','name','data');geometry();texts('name');requireValue(typeof a.data==='string'&&/^iVBORw0KGgo[A-Za-z0-9+/]{10,24000}={0,2}$/.test(a.data));break;
    case 'insert_table':only('x','y','w','h','data','rows','cols');geometry();requireValue(id(a.rows)&&id(a.cols)&&a.rows*a.cols<=256&&
      (a.data===undefined||Array.isArray(a.data)&&a.data.length===a.rows&&a.data.every(row=>Array.isArray(row)&&row.length===a.cols&&row.every(string))));break;
    case 'insert_chart':only('x','y','w','h','categories','type','series','title');geometry();texts('title','type');
      requireValue(Array.isArray(a.categories)&&a.categories.length>0&&a.categories.length<=64&&a.categories.every(string)&&Array.isArray(a.series)&&a.series.length>0&&a.series.length<=16&&
        a.series.every(s=>noExtra(s,['name','values'])&&string(s.name)&&Array.isArray(s.values)&&s.values.length===a.categories.length&&s.values.every(Number.isFinite)));break;
    case 'type_text':only('text');requireValue(string(a.text)&&a.text.length);break;
    case 'select_tool':only('tool','preset');requireValue(['select','shape','textBox'].includes(a.tool));texts('preset');break;
    case 'key':only('key','mods');requireValue(noExtra(a.mods??{},[])&&['Escape','Tab','Left','Right','Up','Down','Home','End'].includes(a.key));break;
    case 'pointer':{
      only('events','mods');const e=a.events;
      if(Array.isArray(e)&&e.length===1&&noExtra(e[0],['kind','x','y'])&&['doubleclick','move'].includes(e[0].kind)){
        requireValue(noExtra(a.mods??{},[])&&[e[0].x,e[0].y].every(v=>Number.isFinite(v)&&v>=0&&v<=10000));break;
      }
      requireValue(noExtra(a.mods??{},[])&&Array.isArray(e)&&e.length>=2&&e.length<=64&&e.every((v,i)=>
        noExtra(v,['kind','x','y'])&&v.kind===(i===0?'down':i===e.length-1?'up':'drag')&&
        [v.x,v.y].every(n=>Number.isFinite(n)&&n>=0&&n<=10000)));break;
    }
    default:requireValue(false);
  }
}

// Only this window's acknowledged AutoSave may bridge the two bindings.
// A newly opened resource, another native edit or intervening input retires it.
export function confirmedAutosave(proof,previous,current){
  if(!proof)return false;
  const {receipt,binding,prior,revision,generation}=proof;
  return receipt.committed===true&&!!receipt.acceptedRevision&&!!receipt.sha256&&
    receipt.documentId===previous.documentId&&receipt.documentId===current.documentId&&
    receipt.path===previous.resourceId&&receipt.path===current.resourceId&&
    current.instanceId===previous.instanceId&&current.sessionId===previous.sessionId&&
    current.generation===generation&&previous.generation===generation&&
    current.revision===revision&&current.binding===binding&&
    ((previous.binding===prior&&previous.revision===receipt.revision)||
     (previous.binding===binding&&previous.revision===revision));
}

export function editor({authorize,read,issue,mark,release,generation,holdStep,confirmSaved}){
  const used=new WeakSet();
  return {generation,holdStep,commands:[],
    async capture(){
      const state=await read();
      return {stamp:JSON.stringify(state),documentId:state.documentId,resourceId:state.resourceId};
    },
    async openWriter(signal,attached,check){
      const owner=crypto.randomUUID();
      let previous=await read(),busy=false;
      signal.throwIfAborted();check();
      signal.addEventListener('abort',()=>release(owner),{once:true});
      return {async write(operation,input,candidate,valid){
        requireValue(!busy&&operation==='deckcraft-mcp'&&candidate&&!used.has(candidate));
        used.add(candidate);
        const call=structuredClone(input), {name,arguments:args}=call;
        validate(name,args);
        const active=()=>{signal.throwIfAborted();requireValue(attached());valid();};
        active();
        const hold=holdStep();
        busy=true;
        try{
          await hold.settled;
          const before=await read();
          active();
          const {instanceId,sessionId,documentId,resourceId}=before;
          requireValue(await authorize(candidate,{instanceId,sessionId,documentId,resourceId,operation})===true);
          active();
          requireValue(previous.documentId===documentId&&previous.resourceId===resourceId&&generation()===before.generation);
          if(name==='save_presentation'&&confirmSaved&&/\.pptx$/i.test(resourceId)&&
             (args.path===undefined||args.path==='/workspace/'+resourceId)&&
             await confirmSaved(previous,before,active)===true){
            active();
            requireValue(generation()===before.generation);
            previous=before;
            return {status:'saved',savedPath:resourceId,state:before,isError:false,
              content:[{type:'text',text:JSON.stringify({saved:true,path:'/workspace/'+resourceId})}]};
          }
          if(!readTools.has(name)&&(previous.revision!==before.revision||previous.binding!==before.binding||
            inputTools.has(name)&&previous.generation!==before.generation))return {applied:false,status:'document-changed'};
          if(inputTools.has(name))mark(owner,'Agent using its own cursor');
          const outcome=await issue(owner,call,before,active);
          if(outcome.status==='saved'){previous=outcome.state;return outcome;}
          const after=await read();
          active();
          requireValue(after.documentId===documentId&&after.binding===before.binding&&after.generation===before.generation);
          if(readTools.has(name)||['screenshot','render_slide','export'].includes(name))requireValue(after.revision===before.revision);
          if(!outcome.isError){
            previous=after;
            if(outcome.cursor)mark(owner,'Agent on slide '+(outcome.cursor.slide+1)+(outcome.cursor.shapes.length?' · shapes '+outcome.cursor.shapes.join(', '):''));
          }
          return outcome;
        }finally{hold.release();busy=false;}
      }};
    }
  };
}
