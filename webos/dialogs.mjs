/** App-owned document choices. All account reads still use the shared service. */
export function canonicalPath(value, {root = false} = {}) {
  if (root && value === '') return value;
  if (typeof value !== 'string' || !value || value.length > 2048 || value.startsWith('/') || value.endsWith('/') ||
      value.split('/').some(p => !p || p === '.' || p === '..' || p.startsWith('.') || /[\0\\]/.test(p))) throw Error('A path relative to My files is required.');
  return value;
}

export function createDialogs({element, temporary = false, signal, check, onChange = () => {}, onClose = () => {}}) {
  let active = null;
  function ask(title, build) {
    check(); if (active) return Promise.reject(Error('Finish the current DeckCraft dialog first.'));
    const node = document.createElement('dialog'), heading = document.createElement('h2'), body = document.createElement('div'), actions = document.createElement('div');
    node.className = 'webos-deckcraft-close webos-deckcraft-dialog'; heading.textContent = title;
    heading.id = 'deckcraft-dialog-' + crypto.randomUUID(); node.setAttribute('aria-labelledby', heading.id); node.append(heading, body, actions); element.append(node);
    return new Promise(resolve => {
      let settled = false;
      const finish = value => { if (settled) return; settled = true; signal.removeEventListener('abort', cancel); active = null; node.close(); node.remove(); if(!signal.aborted)onClose(node.dataset.kind); onChange(); resolve(value); };
      const cancel = () => finish(null); active = node; onChange();
      const button = (label, value, action) => {
        const b = document.createElement('button'); b.type = 'button'; b.textContent = label;
        b.addEventListener('click', () => action ? action() : finish(value)); actions.append(b); return b;
      };
      node.addEventListener('cancel', event => {event.preventDefault(); cancel();}); signal.addEventListener('abort', cancel, {once:true});
      build({node,body,button,finish,valid:()=>!settled&&!signal.aborted}); node.showModal();
      node.querySelector('input,button')?.focus();
    });
  }
  return Object.freeze({
    get active() { return active !== null; },
    path(initial) {
      const suggestedName = initial.split('/').at(-1);
      const extension = /[.][^.]+$/.exec(suggestedName)?.[0] ?? '';
      return ask('Save As', ({node,body,button,finish}) => {
        node.dataset.kind = 'path'; const label = document.createElement('label'), input = document.createElement('input'), error = document.createElement('p');
        label.textContent = temporary ? 'File path in this tab' : 'Account file path'; input.value = initial; input.required = true; input.setAttribute('aria-label',label.textContent); error.setAttribute('role','alert'); label.append(input); body.append(label,error);
        const save = () => {
          try {
            const path = canonicalPath(input.value);
            const name = path.split('/').at(-1);
            finish(name.includes('.') ? path : path + extension);
          } catch (e) {
            error.textContent = e.message;
          }
        };
        input.addEventListener('keydown',event=>{if(event.key==='Enter'){event.preventDefault();save();}});
        button('Save',null,save); button('Cancel',null);
      });
    },
    recover(path, needsCopy) {
      return ask('Recover unsaved DeckCraft document?', ({node,body,button}) => {
        node.dataset.kind = 'recovery'; const message=document.createElement('p');
        message.textContent='A browser-local draft for '+(path||'an untitled document')+' is available. It is not a confirmed account save.'+
          (needsCopy?' The saved file changed or could not be verified; recovered work will require Save As.':'');
        body.append(message); button('Recover draft','recover'); button('Discard draft','discard'); button('Later',null);
      });
    },
    close() {
      return ask('Save changes before closing DeckCraft?', ({node,body,button}) => {
        node.dataset.kind='close'; const message=document.createElement('p');message.textContent='This document has unsaved changes.';body.append(message);
        button('Save','save');button('Discard changes','discard');button('Cancel',null);
      });
    },
    open(files, directory='') {
      return ask(temporary ? 'Open from this tab' : 'Open account document', ({node,body,button,finish,valid}) => {
        node.dataset.kind='open'; const breadcrumb=document.createElement('p'), up=document.createElement('button'), list=document.createElement('div'), status=document.createElement('p');
        up.type='button';up.textContent='Up';status.setAttribute('role','status');list.className='webos-deckcraft-file-list';
        const retry=document.createElement('button');retry.type='button';retry.textContent='Retry';retry.hidden=true;
        retry.style.cssText='min-height:44px;font-size:16px';
        body.append(breadcrumb,up,list,status,retry);let generation=0, current='';
        async function load(path) {
          if(!valid())return;
          const version=++generation;try {
            canonicalPath(path,{root:true});check();current=path;
            breadcrumb.textContent=(temporary?'Files in this tab':'My files')+(path?' / '+path:'');
            status.textContent=temporary ? 'Loading files…' : 'Loading account files…';
            up.disabled=true;retry.hidden=true;list.replaceChildren();
            const result=await files.list(path);check();if(!valid()||version!==generation)return;
            up.disabled=!path;
            for(const entry of result.entries){
              const target=canonicalPath((path?path+'/':'')+entry.name), b=document.createElement('button');b.type='button';b.textContent=entry.name;b.dataset.path=target;
              b.addEventListener('click',()=>{
                if(!valid()||version!==generation)return;
                if(entry.directory)void load(target);else finish({kind:'account',path:target});
              });list.append(b);
            }
            status.textContent=result.entries.length?'Choose a document or folder.':'This folder is empty.';
          } catch(error) {
            if(!valid()||version!==generation)return;
            list.replaceChildren();
            try{check();}catch{status.textContent='This session ended. Close this window.';return;}
            status.textContent='Could not list this folder: '+error.message;
            up.disabled=!current;retry.hidden=false;
          }
        }
        retry.addEventListener('click',()=>{if(!retry.hidden)void load(current);});
        up.addEventListener('click',()=>void load(current.includes('/')?current.slice(0,current.lastIndexOf('/')):''));
        const input=document.createElement('input');input.type='file';input.accept='.pptx,.potx,.ppsx,.deckcraft';input.hidden=true;body.append(input);
        input.addEventListener('change',()=>{const file=input.files?.[0];if(!file)return;if(file.size>128*1024*1024){status.textContent='File exceeds 128 MiB.';return;}finish({kind:'import',file});});
        button('Import from this device',null,()=>{input.value='';if(typeof input.showPicker==='function')input.showPicker();else input.click();});button('Cancel',null);
        void load(directory);
      });
    }
  });
}
