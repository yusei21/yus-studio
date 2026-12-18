const $=s=>document.querySelector(s);
const content=$('#content'),createDialog=$('#createDialog'),detailDialog=$('#detailDialog');
let projects=[],catalog=null,config={runtime:false},selected=null,current=null,view='projects',catalogTab='skills',query='',department='all',toastTimer,pipelineProvider='codex',pollBusy=false;
const esc=v=>String(v??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const providerInfo=id=>config.providers?.find(p=>p.id===id)||{id,name:id,configured:false,needs_workspace:true};
const date=v=>new Date(v).toLocaleString('pt-BR',{dateStyle:'short',timeStyle:'short'});
const statusNames={pending:'Pendente',launching:'Iniciando',session:'Sessão vinculada',stopped:'Interrompida',approved:'Aprovada',uncertain:'Verificar início',running:'Executando',generated:'Revisar resultado',failed:'Falhou'};
async function api(url,body){
  const res=await fetch(url,body===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});
  const value=await res.json();if(!res.ok)throw Error(value.error||'Falha na solicitação.');return value;
}
function toast(msg,error=false){const el=$('#toast');el.textContent=msg;el.className='toast-show'+(error?' error':'');clearTimeout(toastTimer);toastTimer=setTimeout(()=>{el.className='';},4200);}
function metric(label,value,desc,accent=false){return `<div class="metric ${accent?'accent':''}"><span>${esc(label)}</span><strong>${esc(value)}</strong><small>${esc(desc)}</small></div>`;}
function empty(title,description,action=''){return `<div class="empty"><h2>${esc(title)}</h2><p>${esc(description)}</p>${action}</div>`;}
function nav(){
  document.querySelectorAll('.nav').forEach(b=>b.classList.toggle('active',b.dataset.view===view));
  $('#projectList').innerHTML=projects.map(p=>`<button class="project-nav ${view==='project'&&selected===p.id?'active':''}" data-project="${esc(p.id)}" title="${esc(p.name)}">${esc(p.name)}</button>`).join('');
  $('#runtimeDot').classList.toggle('on',config.runtime);
  $('#runtimeLabel').textContent=config.runtime?'Provedores detectados':'Sem provedores detectados';
  $('#runtimeDetail').textContent='Configurações e diagnóstico';
  $('#crumb').textContent=view==='project'?(current?.project.name||'Projeto'):({projects:'Projetos',catalog:'Catálogo YUS',activity:'Atividade'}[view]||'Projetos');
}
function home(){
  const skills=catalog.departments.reduce((sum,d)=>sum+d.skills.length,0);
  content.innerHTML=`<div class="intro"><div><h1>Projetos</h1><p>Planeje, organize e acompanhe o desenvolvimento com agentes YUS.</p></div></div>
    <div class="metrics">${metric('Projetos',projects.length,'No workspace',true)}${metric('Agentes',catalog.agents.length,'Catálogo YUS')}${metric('Skills',skills,'Em '+catalog.departments.length+' departamentos')}${metric('Etapas aprovadas',projects.reduce((s,p)=>s+p.approved,0),'Revisão humana')}</div>
    <div class="section-title"><h2>Seus projetos</h2><span>${projects.length} projeto(s)</span></div>
    <div class="projects">${projects.length?projects.map(p=>`<button class="project-card" data-project="${esc(p.id)}"><div class="card-top"><span class="state ${p.approved===6?'approved':''}">${p.approved===6?'Concluído':'Em planejamento'}</span></div><h3>${esc(p.name)}</h3><p>${esc(p.brief)}</p><progress value="${p.approved}" max="6" aria-label="Etapas aprovadas"></progress><div class="card-foot"><span>${p.approved} de 6 etapas aprovadas</span><span>Abrir projeto</span></div></button>`).join(''):empty('Crie seu primeiro projeto','Transforme uma ideia em um plano com seis etapas, agentes e skills selecionadas.', '<button class="primary" data-example>Criar projeto de exemplo</button><button class="secondary" data-new>Novo projeto em branco</button>')}</div>`;
}
function activityList(items){return items.length?`<ul class="activity">${items.map(a=>`<li><div>${esc(a.message)}<small>${esc(date(a.created_at))}</small></div></li>`).join('')}</ul>`:'<div class="panel-body"><p>Nenhuma atividade registrada.</p></div>';}
function projectView(){
  const {project:p,tasks,activity,active}=current;
  const executed=tasks.filter(t=>t.verified).length, approved=tasks.filter(t=>t.verified&&t.state==='approved').length;
  const legacy=tasks.some(t=>t.state==='approved'&&!t.verified);
  const next=tasks.find(t=>!t.verified),running=tasks.find(t=>t.state==='running');
  const choices=(config.providers||[]).filter(x=>x.id!=='ollama');
  if(!choices.some(x=>x.id===pipelineProvider&&x.configured))pipelineProvider=choices.find(x=>x.configured)?.id||'codex';
  content.innerHTML=`<div class="intro"><div><h1>${esc(p.name)}</h1><p>${esc(p.brief)}</p></div><div class="run-controls"><button class="secondary" data-edit ${active?'disabled':''}>Editar projeto</button><button class="secondary" data-restart ${active?'disabled':''}>Reiniciar pipeline</button><button class="secondary danger" data-delete ${active?'disabled':''}>Excluir projeto</button><button class="secondary" data-view="projects">Projetos</button></div></div>
    ${legacy?'<div class="notice"><strong>Projeto antigo:</strong> as aprovações manuais sem evidência não contam como execução. Clique em Executar projeto para reabrir as etapas necessárias e desenvolver de verdade.</div>':''}
    ${!config.runtime?'<div class="notice"><strong>Nenhum agente detectado.</strong> Abra Provedores de IA para verificar a instalação e atualizar o diagnóstico.</div>':''}
    <div class="run-bar"><div><h2>${active?'Pipeline em execução':executed===6?'Execução concluída · revise os resultados':'Executar projeto'}</h2><p>${active?'Acompanhe os logs abaixo. O pipeline para se uma etapa falhar.':'O agente trabalha no mesmo Git em cada etapa. As aprovações são feitas após a execução.'}</p></div>
      <div class="run-controls"><select id="pipelineProvider" aria-label="Provedor do pipeline" ${active?'disabled':''}>${choices.map(x=>`<option value="${esc(x.id)}" ${x.id===pipelineProvider?'selected':''} ${x.configured?'':'disabled'}>${esc(x.name)}${x.configured?'':' (ausente)'}</option>`).join('')}</select><button class="primary" data-run ${active||executed===6||!providerInfo(pipelineProvider).configured?'disabled':''}>${active?'Executando…':'Executar projeto'}</button>${active?'<button class="secondary danger" data-cancel>Cancelar execução</button>':''}</div>
    </div>
    <div class="metrics">${metric('Execução',Math.round(executed/6*100)+'%',executed+' de 6 etapas verificadas',true)}${metric('Aprovação',approved+'/6','Resultados revisados')}${metric('Etapa atual',running?running.position+1:next?next.position+1:'Final',running?.title||next?.title||'Revisão final')}${metric('Skills',new Set(tasks.flatMap(t=>t.skills)).size,'Seleção por etapa')}</div>
    <div class="workflow"><div class="left-stack"><section class="panel"><div class="panel-header"><h2>Pipeline de desenvolvimento</h2><small>${executed}/6 executadas</small></div><div class="step-list">${tasks.map(t=>`<article class="step ${esc(t.verified?t.state:t.state==='approved'?'uncertain':t.state)}"><div class="step-icon">${t.verified?'OK':String(t.position+1).padStart(2,'0')}</div><div><h3>${esc(t.title)}</h3><p>${esc(t.objective)}</p><span class="agent">${esc(t.agent)} · ${esc(providerInfo(t.provider).name)}</span></div><div class="step-actions"><span class="state ${esc(t.verified?t.state:t.state==='approved'?'uncertain':t.state)}">${esc(t.state==='approved'&&!t.verified?'Sem execução':statusNames[t.state]||t.state)}</span><button class="secondary sm" data-task="${esc(t.id)}">Detalhes</button></div></article>`).join('')}</div></section>
    <section class="panel"><div class="panel-header"><h2>Terminal de execução</h2><small>${active?'Ao vivo':'Histórico'}</small></div><pre class="terminal" id="liveLog">${esc((running||[...tasks].reverse().find(t=>t.run_id))?.output||'Aguardando a primeira execução real.')}</pre></section></div>
      <aside class="right-panel"><section class="panel"><div class="panel-header"><h2>Arquivos do projeto</h2><button class="secondary sm" data-files>Explorar</button></div><div class="panel-body"><p>Visualize os arquivos e alterações Git produzidos pelos agentes.</p></div></section><section class="panel"><div class="panel-header"><h2>Workspace</h2></div><div class="panel-body"><p>Diretório: <strong>${esc(p.workspace||'Não configurado')}</strong></p><p>A pasta é criada no primeiro uso se não existir.</p><div class="manage-actions"><button class="secondary sm" data-folder>Abrir pasta</button><button class="primary sm" data-app>Executar aplicativo</button></div></div></section><section class="panel"><div class="panel-header"><h2>Atividade</h2></div>${activityList(activity)}</section></aside>
    </div>`;
  $('#pipelineProvider')?.addEventListener('change',e=>{pipelineProvider=e.target.value;});
  const log=$('#liveLog');if(log&&active)log.scrollTop=log.scrollHeight;
}
function catalogView(){
  content.innerHTML=`<div class="intro"><div><h1>Catálogo YUS</h1><p>Explore agentes e skills disponíveis no repositório de origem.</p></div><a class="secondary" href="https://github.com/yusei21/yus" target="_blank" rel="noreferrer">Ver repositório</a></div>
    <div class="select-tab"><button class="secondary ${catalogTab==='skills'?'active':''}" data-tab="skills">Skills</button><button class="secondary ${catalogTab==='agents'?'active':''}" data-tab="agents">Agentes</button></div>
    <div class="catalog-tools"><input id="search" placeholder="Buscar por nome ou departamento..." aria-label="Buscar catálogo" value="${esc(query)}"><select id="department" aria-label="Filtrar departamento" ${catalogTab==='agents'?'disabled':''}><option value="all">Todos os departamentos</option>${catalog.departments.map(d=>`<option value="${esc(d.id)}" ${department===d.id?'selected':''}>${esc(d.title)}</option>`).join('')}</select></div><div id="results"></div>`;
  $('#search').addEventListener('input',e=>{query=e.target.value;catalogResults();});
  $('#department').addEventListener('change',e=>{department=e.target.value;catalogResults();});catalogResults();
}
function catalogResults(){
  const q=query.toLowerCase().trim();
  const items=catalogTab==='skills'?catalog.departments.filter(d=>department==='all'||d.id===department).flatMap(d=>d.skills.map(name=>({name,title:d.title,url:'https://github.com/yusei21/yus/tree/main/skills/'+encodeURIComponent(d.id)+'/'+encodeURIComponent(name)}))):catalog.agents.map(name=>({name,title:'Agente especializado',url:'https://github.com/yusei21/yus/blob/main/agents/'+encodeURIComponent(name)+'.md'}));
  const matches=items.filter(i=>(i.name+' '+i.title).toLowerCase().includes(q));
  $('#results').innerHTML=`<div class="counter">${matches.length} resultado(s)</div><div class="catalog-grid">${matches.length?matches.map(i=>`<article class="catalog-card"><h3>${esc(i.name)}</h3><p>${esc(i.title)}</p><a href="${esc(i.url)}" target="_blank" rel="noreferrer">Ver no GitHub</a></article>`).join(''):empty('Nada encontrado','Tente outro termo de pesquisa.')}</div>`;
}
async function activityView(){
  const data=(await Promise.all(projects.map(p=>api('/api/projects/'+p.id)))).flatMap(d=>d.activity.map(a=>({...a,message:d.project.name+' · '+a.message}))).sort((a,b)=>b.id-a.id);
  if(view!=='activity')return;
  content.innerHTML=`<div class="intro"><div><h1>Atividade</h1><p>Histórico das ações registradas no workspace.</p></div></div><section class="panel"><div class="panel-header"><h2>Eventos recentes</h2></div>${activityList(data)}</section>`;
}
async function render(){
  nav();
  if(view==='projects')home();
  else if(view==='catalog')catalogView();
  else if(view==='activity')await activityView();
  else if(view==='project')projectView();
}
async function reload(){projects=await api('/api/projects');if(selected)current=await api('/api/projects/'+selected);await render();}
async function openProject(id){selected=id;view='project';current=await api('/api/projects/'+id);await render();}
function newProject(example=false){
  $('#createForm').reset();
  if(example){$('#createForm').elements.name.value='API de tarefas';$('#createForm').elements.brief.value='Criar uma API de gerenciamento de tarefas com cadastro, listagem, edição e conclusão. Persistir informações em banco local e incluir testes automatizados.';}
  createDialog.showModal();
}
function closeButton(){return '<button type="button" class="icon-btn close" aria-label="Fechar">×</button>';}
function taskDetails(id){
  const t=current.tasks.find(t=>t.id===id);if(!t)return;
  const unlocked=current.tasks.every(o=>o.position>=t.position||o.verified),provider=providerInfo(t.provider);
  const canChoose=!current.active&&['pending','stopped','failed'].includes(t.state);
  const canLaunch=unlocked&&provider.configured&&canChoose&&!(t.provider==='ollama'&&[2,3].includes(t.position));
  const canApprove=!current.active&&unlocked&&t.verified&&t.state==='generated';
  const canReopen=!current.active&&['approved','generated','failed'].includes(t.state);
  detailDialog.dataset.kind='task';detailDialog.dataset.task=id;
  $('#detailBody').innerHTML=`<div class="dialog-header"><div><h2>${esc(t.title)}</h2><p>${esc(t.objective)} · ${esc(t.agent)}</p></div>${closeButton()}</div><span class="state ${esc(t.state)}">${esc(t.state==='approved'&&!t.verified?'Aprovação antiga sem execução':statusNames[t.state])}</span>
    ${!unlocked?'<div class="detail-section"><p>Execute as etapas anteriores para continuar.</p></div>':''}
    <div class="detail-section"><h3>Provedor de IA</h3><select id="taskProvider" aria-label="Provedor de IA" ${canChoose?'':'disabled'}>${(config.providers||[]).map(p=>`<option value="${esc(p.id)}" ${t.provider===p.id?'selected':''}>${esc(p.name)}${p.configured?'':' — não detectado'}</option>`).join('')}</select>${canChoose?'<button class="secondary sm provider-save" data-act="provider">Salvar provedor</button>':''}
    <p>${provider.configured?'CLI ou servidor detectado. Autenticação será verificada na execução.':'Abra Provedores de IA para instalar ou diagnosticar.'}</p>
    ${t.provider==='ollama'?`<label>Modelo local<select id="taskModel" ${canChoose?'':'disabled'}>${(provider.models||[]).map(m=>`<option value="${esc(m)}" ${m===(t.model||provider.model)?'selected':''}>${esc(m)}</option>`).join('')}</select></label><p>Ollama gera texto; não implementa nem executa testes.</p>`:''}
    </div>
    <div class="detail-section"><h3>Skills sugeridas</h3><div class="chips">${t.skills.map(s=>`<span class="chip">${esc(s)}</span>`).join('')}</div></div>
    <div class="detail-section"><h3>Instrução</h3><pre>${esc(t.prompt)}</pre><button class="secondary sm" data-copy="${esc(t.id)}">Copiar instrução</button></div>
    <div class="detail-section"><h3>Logs e resultado</h3><pre class="terminal" id="taskLog">${esc(t.output||'Nenhuma execução registrada.')}</pre></div>
    ${t.state==='uncertain'?'<p>Confira o terminal e os processos antes de redefinir.</p>':''}
    <div class="dialog-footer">${current.active?'<button class="secondary danger" data-cancel>Cancelar execução</button>':''}${t.state==='session'&&!current.active?'<button class="secondary" data-act="refresh">Atualizar sessão antiga</button><button class="secondary" data-act="stop">Interromper sessão antiga</button>':''}
    ${t.state==='uncertain'?'<button class="secondary" data-act="reset">Redefinir</button>':''}
    ${canReopen?'<button class="secondary" data-act="reopen">Reabrir etapa</button>':''}
    ${canLaunch?'<button class="primary" data-act="launch">'+(t.provider==='ollama'?'Gerar resposta':'Executar etapa')+'</button>':''}
    ${canApprove?'<button class="primary" data-act="approve">Aprovar resultado</button>':''}</div>`;
  if(!detailDialog.open)detailDialog.showModal();
  if(current.active){let log=$('#taskLog');log.scrollTop=log.scrollHeight;}
}
async function runtimeHelp(){
  detailDialog.dataset.kind='settings';config=await api('/api/config');nav();
  $('#detailBody').innerHTML=`<div class="dialog-header"><div><h2>Provedores de IA</h2><p>Diagnóstico local e autenticação.</p></div>${closeButton()}</div><div class="detail-section"><p>Workspace: ${esc(config.workspace_root||'Não configurado')}</p></div>${config.providers.map(p=>`<div class="detail-section provider-card"><h3>${esc(p.name)} <span class="state ${p.configured?'approved':'failed'}">${p.configured?'Detectado':'Não detectado'}</span></h3><p>${esc(p.version||((p.models||[]).join(', '))||'Instale o provedor e execute o comando abaixo.')}</p><pre>${esc(p.id==='codex'?'codex login':p.id==='claude'?'claude':'ollama serve\nollama pull qwen2.5-coder:7b')}</pre></div>`).join('')}<div class="detail-section"><p>Faça login no terminal. O painel não recebe senhas nem chaves. A detecção não confirma autenticação ou saldo.</p><button class="secondary" data-diagnose>Atualizar diagnóstico</button></div>`;
  if(!detailDialog.open)detailDialog.showModal();
}
async function showFiles(){
  detailDialog.dataset.kind='files';
  const data=await api('/api/projects/'+selected+'/files');
  $('#detailBody').innerHTML=`<div class="dialog-header"><div><h2>Arquivos gerados</h2><p>${esc(current.project.workspace)}</p></div>${closeButton()}</div><div class="detail-section"><h3>Git status</h3><pre>${esc(data.status||'Sem alterações pendentes.')}</pre></div><div class="file-list">${data.files?.length?data.files.map(f=>`<button class="file-row" data-file="${esc(f)}">${esc(f)}</button>`).join(''):'<p>Nenhum arquivo disponível ainda.</p>'}</div><div class="detail-section" id="filePreview"></div>`;
  if(!detailDialog.open)detailDialog.showModal();
}
function manageDialog(kind){
  const p=current.project;detailDialog.dataset.kind=kind;
  const edit=kind==='edit';
  $('#detailBody').innerHTML=`<div class="dialog-header"><div><h2>${edit?'Editar projeto':'Excluir projeto'}</h2><p>${edit?'Alterar informações do workspace.':'Selecione o que deseja remover.'}</p></div>${closeButton()}</div>
  <form id="manageForm">${edit?`<label>Nome<input name="name" required maxlength="100" value="${esc(p.name)}"></label><label>Descrição<textarea name="brief" required maxlength="4000" rows="5">${esc(p.brief)}</textarea></label><label>Diretório<input name="workspace" required maxlength="500" value="${esc(p.workspace)}"></label><p>Alterar descrição ou diretório redefine as etapas. Os arquivos existentes são preservados.</p>`:`<label>Remoção<select name="mode"><option value="record">Somente registro do Studio</option><option value="files">Registro e mover pasta local para a lixeira do workspace</option></select></label><p>O histórico das etapas será removido. A opção de mover a pasta preserva os arquivos em .yus-studio-trash.</p><label>Digite o nome exato: ${esc(p.name)}<input name="confirmation" required autocomplete="off"></label>`}
  <div class="dialog-footer"><button type="button" class="secondary close">Cancelar</button><button class="${edit?'primary':'secondary danger'}" type="submit">${edit?'Salvar alterações':'Excluir projeto'}</button></div></form>`;
  $('#manageForm').addEventListener('submit',async e=>{
    e.preventDefault();const b=e.target.querySelector('[type=submit]');b.disabled=true;
    try{const data=Object.fromEntries(new FormData(e.target));
      if(edit&&(data.brief!==p.brief||data.workspace!==p.workspace)&&!confirm('Redefinir as etapas? Os arquivos serão mantidos.'))return;
      const r=await api('/api/projects/'+p.id+'/manage',edit?{action:'edit',...data,reset_confirmed:true}:{action:'delete',confirmation:data.confirmation,move_files:data.mode==='files'});
      detailDialog.close();
      if(!edit){selected=null;current=null;view='projects';}
      await reload();toast(r.trash?'Pasta movida para '+r.trash:edit?'Projeto atualizado.':'Projeto excluído.');
    }catch(e){toast(e.message,true);}finally{b.disabled=false;}
  });
  if(!detailDialog.open)detailDialog.showModal();
}
async function appDialog(){
  detailDialog.dataset.kind='app';
  $('#detailBody').innerHTML=`<div class="dialog-header"><div><h2>Executar aplicativo</h2><p>Revise o código antes de executar. Rust e Node.js.</p></div>${closeButton()}</div><div id="appProfiles">Detectando aplicativos...</div>`;
  if(!detailDialog.open)detailDialog.showModal();
  await refreshApps();
}
async function refreshApps(){
  const id=selected,data=await api('/api/projects/'+id+'/app');
  if(selected!==id||!detailDialog.open||detailDialog.dataset.kind!=='app')return;
  const root=$('#appProfiles');
  const ports=Object.fromEntries([...root.querySelectorAll('[data-port]')].map(x=>[x.dataset.port,x.value]));
  root.innerHTML=data.profiles.length?data.profiles.map(p=>`<div class="detail-section"><h3>${esc(p.command)}</h3><p>${esc(p.directory)}</p><label>Porta local<input type="number" min="1024" max="65535" data-port="${esc(p.id)}" value="${esc(ports[p.id]||p.port)}" ${p.state==='running'?'disabled':''}></label><p>Estado: ${esc(({idle:'Parado',running:'Em execução',completed:'Finalizado',failed:'Falhou',stopped:'Interrompido'})[p.state]||p.state)}</p><div class="manage-actions">${p.state==='running'?`<button class="secondary danger" data-app-action="stop" data-profile="${esc(p.id)}">Parar</button>`:`<button class="primary" data-app-action="start" data-profile="${esc(p.id)}">Iniciar</button>${p.node?`<button class="secondary" data-app-action="install" data-profile="${esc(p.id)}">Instalar dependências</button>`:''}`}${p.state==='running'&&p.action==='start'?`<a class="secondary" href="http://127.0.0.1:${p.port}" target="_blank" rel="noreferrer">Abrir endereço esperado</a>`:''}</div><p>O endereço depende da configuração do aplicativo. Consulte os logs.</p><pre class="terminal app-log">${esc(p.logs||'Nenhuma execução ainda.')}</pre></div>`).join(''):'<p>Nenhum aplicativo Rust ou Node executável foi encontrado. Execute a implementação primeiro e verifique os arquivos gerados.</p>';
  root.querySelectorAll('.app-log').forEach(x=>x.scrollTop=x.scrollHeight);
}
document.addEventListener('click',async e=>{
  const b=e.target.closest('button');if(!b)return;
  try{
    if(b.classList.contains('close'))return b.closest('dialog').close();
    if(b.id==='newTop'||b.id==='newSide'||b.hasAttribute('data-new'))return newProject();
    if(b.hasAttribute('data-example'))return newProject(true);
    if(b.id==='runtimeHelp'||b.hasAttribute('data-diagnose'))return await runtimeHelp();
    if(b.hasAttribute('data-edit'))return manageDialog('edit');
    if(b.hasAttribute('data-delete'))return manageDialog('delete');
    if(b.hasAttribute('data-restart')){
      if(!confirm('Reiniciar todas as etapas? Os arquivos serão preservados e os resultados anteriores limpos.'))return;
      await api('/api/projects/'+selected+'/manage',{action:'restart',confirmed:true});await reload();return toast('Pipeline redefinido. Clique em Executar projeto.');
    }
    if(b.hasAttribute('data-cancel')){
      if(!confirm('Cancelar a execução atual? Alterações parciais serão preservadas.'))return;
      await api('/api/projects/'+selected+'/manage',{action:'cancel'});return toast('Cancelamento solicitado.');
    }
    if(b.hasAttribute('data-folder')){
      const r=await api('/api/projects/'+selected+'/manage',{action:'open_folder'});return toast('Pasta: '+r.path);
    }
    if(b.hasAttribute('data-app'))return await appDialog();
    if(b.dataset.appAction){
      const action=b.dataset.appAction,profile=b.dataset.profile;
      const port=Number([...document.querySelectorAll('[data-port]')].find(x=>x.dataset.port===profile)?.value);
      if(action!=='stop'&&!confirm('Confirma que revisou o código e deseja '+(action==='install'?'instalar dependências (scripts de instalação podem executar código)':'executar o código local')+'?'))return;
      b.disabled=true;try{await api('/api/projects/'+selected+'/app',{action,profile,port,confirmed:true});await refreshApps();}finally{b.disabled=false;}return;
    }
    if(b.hasAttribute('data-files'))return await showFiles();
    if(b.dataset.file){const data=await api('/api/projects/'+selected+'/preview?path='+encodeURIComponent(b.dataset.file));$('#filePreview').innerHTML='<h3>'+esc(b.dataset.file)+'</h3><pre>'+esc(data.content)+'</pre>';return;}
    if(b.hasAttribute('data-run')){
      if(!confirm('Executar as etapas restantes com '+providerInfo(pipelineProvider).name+'? O agente poderá editar arquivos e consumir créditos. Aprovações antigas sem execução serão reabertas.'))return;
      b.disabled=true;try{await api('/api/projects/'+selected+'/run',{provider:pipelineProvider});await reload();toast('Pipeline iniciado.');}finally{b.disabled=false;}return;
    }
    if(b.dataset.project)return await openProject(b.dataset.project);
    if(b.dataset.view){view=b.dataset.view;await render();return;}
    if(b.dataset.tab){catalogTab=b.dataset.tab;query='';department='all';return catalogView();}
    if(b.dataset.task)return taskDetails(b.dataset.task);
    if(b.dataset.copy){const t=current.tasks.find(t=>t.id===b.dataset.copy);await navigator.clipboard.writeText(t.prompt);return toast('Instrução copiada.');}
    if(b.dataset.act){
      const verb=b.dataset.act,id=detailDialog.dataset.task;
      if(verb==='approve'&&!confirm('Confirma que revisou o resultado e os arquivos desta etapa?'))return;
      const t=current.tasks.find(t=>t.id===id);
      const chosen=$('#taskProvider')?.value;
      if(verb==='launch'&&chosen!==t.provider){toast('Salve o provedor antes de iniciar.',true);return;}
      if(verb==='launch'&&!confirm(t.provider==='ollama'?'Enviar a instrução ao Ollama configurado? O modelo gera uma resposta de texto.':'Iniciar '+providerInfo(t.provider).name+' no repositório deste projeto? A execução pode consumir créditos do provedor.'))return;
      if(verb==='provider'&&t.state!=='pending'&&chosen!==t.provider&&!confirm('Trocar provedor limpa o resultado anterior desta etapa. Continuar?'))return;
      if(verb==='reopen'&&!confirm('Reabrir esta etapa e as seguintes? Os registros de resultado serão limpos, mas os arquivos do Git serão preservados.'))return;
      if(verb==='reset'&&!confirm('Você verificou que não há execução desta tarefa em andamento?'))return;
      if(verb==='stop'&&!confirm('Interromper a sessão vinculada?'))return;
      detailDialog.querySelectorAll('button').forEach(x=>x.disabled=true);
      try{await api('/api/tasks/'+id+'/'+verb,verb==='provider'?{provider:chosen}:verb==='launch'?{model:$('#taskModel')?.value}:{});toast('Etapa atualizada.');}catch(err){toast(err.message,true);}
      await reload();taskDetails(id);
    }
  }catch(err){toast(err.message,true);}
});
$('#createForm').addEventListener('submit',async e=>{
  e.preventDefault();const submit=e.target.querySelector('[type=submit]');submit.disabled=true;
  try{const p=await api('/api/projects',Object.fromEntries(new FormData(e.target)));createDialog.close();projects=await api('/api/projects');await openProject(p.id);toast('Projeto criado.');}
  catch(err){toast(err.message,true);}finally{submit.disabled=false;}
});
setInterval(async()=>{
  if(pollBusy||view!=='project'||!selected)return;
  if(detailDialog.open&&detailDialog.dataset.kind==='app'&&!document.activeElement?.matches('[data-port]')){
    pollBusy=true;try{await refreshApps();}catch(e){console.warn(e.message);}finally{pollBusy=false;}
  }
  if(!current?.active)return;
  pollBusy=true;const id=selected;
  try{const next=await api('/api/projects/'+id);if(selected!==id||view!=='project')return;
    const wasActive=current.active;current=next;projectView();
    if(detailDialog.open&&detailDialog.dataset.kind==='task')taskDetails(detailDialog.dataset.task);
    if(wasActive&&!next.active){projects=await api('/api/projects');nav();toast('Execução finalizada. Confira os resultados.');}
  }catch(e){console.warn(e.message);}finally{pollBusy=false;}
},1500);
try{[catalog,config,projects]=await Promise.all([api('/api/catalog'),api('/api/config'),api('/api/projects')]);await render();}catch(err){content.textContent='Não foi possível carregar o workspace: '+err.message;}
