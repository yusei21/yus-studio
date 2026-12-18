const $=s=>document.querySelector(s);
const content=$('#content'),createDialog=$('#createDialog'),detailDialog=$('#detailDialog');
let projects=[],catalog=null,config={runtime:false},selected=null,current=null,view='projects',catalogTab='skills',query='',department='all',toastTimer;
const esc=v=>String(v??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const providerInfo=id=>config.providers?.find(p=>p.id===id)||{id,name:id,configured:false,needs_workspace:true};
const date=v=>new Date(v).toLocaleString('pt-BR',{dateStyle:'short',timeStyle:'short'});
const statusNames={pending:'Pendente',launching:'Iniciando',session:'Sessão vinculada',stopped:'Interrompida',approved:'Aprovada',uncertain:'Verificar início',running:'Gerando',generated:'Resposta pronta',failed:'Falhou'};
async function api(url,body){
  const res=await fetch(url,body===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});
  const value=await res.json();if(!res.ok)throw Error(value.error||'Falha na solicitação.');return value;
}
function toast(msg,error=false){const el=$('#toast');el.textContent=msg;el.className='toast-show'+(error?' error':'');clearTimeout(toastTimer);toastTimer=setTimeout(()=>{el.className='';},4200);}
function metric(label,value,desc,accent=false){return `<div class="metric ${accent?'accent':''}"><span>${esc(label)}</span><strong>${esc(value)}</strong><small>${esc(desc)}</small></div>`;}
function empty(title,description,action=''){return `<div class="empty"><div class="project-symbol">◇</div><h2>${esc(title)}</h2><p>${esc(description)}</p>${action}</div>`;}
function nav(){
  document.querySelectorAll('.nav').forEach(b=>b.classList.toggle('active',b.dataset.view===view));
  $('#projectList').innerHTML=projects.map(p=>`<button class="project-nav ${view==='project'&&selected===p.id?'active':''}" data-project="${esc(p.id)}" title="${esc(p.name)}">${esc(p.name)}</button>`).join('');
  $('#runtimeDot').classList.toggle('on',config.runtime);
  $('#runtimeLabel').textContent=config.runtime?'Runtime configurado':'Runtime não configurado';
  $('#runtimeDetail').textContent=config.runtime?'Provedores configurados':'Planejamento manual';
  $('#crumb').textContent=view==='project'?(current?.project.name||'Projeto'):({projects:'Projetos',catalog:'Catálogo YUS',activity:'Atividade'}[view]||'Projetos');
}
function home(){
  const skills=catalog.departments.reduce((sum,d)=>sum+d.skills.length,0);
  content.innerHTML=`<div class="intro"><div><h1>Projetos</h1><p>Planeje, organize e acompanhe o desenvolvimento com agentes YUS.</p></div></div>
    <div class="metrics">${metric('Projetos',projects.length,'No workspace',true)}${metric('Agentes',catalog.agents.length,'Catálogo YUS')}${metric('Skills',skills,'Em '+catalog.departments.length+' departamentos')}${metric('Etapas aprovadas',projects.reduce((s,p)=>s+p.approved,0),'Revisão humana')}</div>
    <div class="section-title"><h2>Seus projetos</h2><span>${projects.length} projeto(s)</span></div>
    <div class="projects">${projects.length?projects.map(p=>`<button class="project-card" data-project="${esc(p.id)}"><div class="card-top"><div class="project-symbol">⌘</div><span class="state ${p.approved===6?'approved':''}">${p.approved===6?'Concluído':'Em planejamento'}</span></div><h3>${esc(p.name)}</h3><p>${esc(p.brief)}</p><progress value="${p.approved}" max="6" aria-label="Etapas aprovadas"></progress><div class="card-foot"><span>${p.approved} de 6 etapas aprovadas</span><span>Abrir projeto →</span></div></button>`).join(''):empty('Crie seu primeiro projeto','Transforme uma ideia em um plano com seis etapas, agentes e skills selecionadas.', '<button class="primary" data-example>＋ Criar projeto de exemplo</button><button class="secondary" data-new>Novo projeto em branco</button>')}</div>`;
}
function activityList(items){return items.length?`<ul class="activity">${items.map(a=>`<li><div>${esc(a.message)}<small>${esc(date(a.created_at))}</small></div></li>`).join('')}</ul>`:'<div class="panel-body"><p>Nenhuma atividade registrada.</p></div>';}
function projectView(){
  const {project:p,tasks,activity}=current;const approved=tasks.filter(t=>t.state==='approved').length;
  const next=tasks.find(t=>t.state!=='approved');
  content.innerHTML=`<div class="intro"><div><h1>${esc(p.name)}</h1><p>${esc(p.brief)}</p></div><button class="secondary" data-view="projects">← Projetos</button></div>
    ${config.runtime?'':'<div class="notice"><strong>Modo manual.</strong> Planeje e aprove etapas localmente. Configure YUS 2.0 ou Ollama para executar com IA.</div>'}
    <div class="metrics">${metric('Progresso',Math.round(approved/6*100)+'%',approved+' de 6 etapas',true)}${metric('Próxima etapa',next?next.position+1:'✓',next?.title||'Concluído')}${metric('Execuções com IA',tasks.filter(t=>t.session_id||t.model).length,'Sessões ou gerações')}${metric('Skills do plano',new Set(tasks.flatMap(t=>t.skills)).size,'Seleção por etapa')}</div>
    <div class="workflow"><section class="panel"><div class="panel-header"><h2>Pipeline de desenvolvimento</h2><small>${approved}/6 aprovadas</small></div><div class="step-list">${tasks.map(t=>`<article class="step ${esc(t.state)}"><div class="step-icon">${t.state==='approved'?'✓':String(t.position+1).padStart(2,'0')}</div><div><h3>${esc(t.title)}</h3><p>${esc(t.objective)}</p><span class="agent">◈ ${esc(t.agent)} · ${esc(providerInfo(t.provider).name)}</span></div><div class="step-actions"><span class="state ${esc(t.state)}">${esc(statusNames[t.state]||t.state)}</span><button class="secondary sm" data-task="${esc(t.id)}">Detalhes →</button></div></article>`).join('')}</div></section>
      <aside class="right-panel"><section class="panel"><div class="panel-header"><h2>Atividade</h2></div>${activityList(activity)}</section><section class="panel"><div class="panel-header"><h2>Workspace</h2></div><div class="panel-body"><p>Diretório: <strong>${esc(p.workspace||'Não configurado')}</strong></p><p>Claude e Codex usam worktrees do Git. Ollama gera respostas de texto. A aprovação é manual.</p></div></section><section class="panel"><div class="panel-header"><h2>Skills prioritárias</h2></div><div class="panel-body"><div class="chips">${[...new Set(tasks.flatMap(t=>t.skills))].map(s=>`<span class="chip">${esc(s)}</span>`).join('')}</div></div></section></aside>
    </div>`;
}
function catalogView(){
  content.innerHTML=`<div class="intro"><div><h1>Catálogo YUS</h1><p>Explore agentes e skills disponíveis no repositório de origem.</p></div><a class="secondary" href="https://github.com/yusei21/yus" target="_blank" rel="noreferrer">Ver repositório ↗</a></div>
    <div class="select-tab"><button class="secondary ${catalogTab==='skills'?'active':''}" data-tab="skills">Skills</button><button class="secondary ${catalogTab==='agents'?'active':''}" data-tab="agents">Agentes</button></div>
    <div class="catalog-tools"><input id="search" placeholder="Buscar por nome ou departamento..." aria-label="Buscar catálogo" value="${esc(query)}"><select id="department" aria-label="Filtrar departamento" ${catalogTab==='agents'?'disabled':''}><option value="all">Todos os departamentos</option>${catalog.departments.map(d=>`<option value="${esc(d.id)}" ${department===d.id?'selected':''}>${esc(d.title)}</option>`).join('')}</select></div><div id="results"></div>`;
  $('#search').addEventListener('input',e=>{query=e.target.value;catalogResults();});
  $('#department').addEventListener('change',e=>{department=e.target.value;catalogResults();});catalogResults();
}
function catalogResults(){
  const q=query.toLowerCase().trim();
  const items=catalogTab==='skills'?catalog.departments.filter(d=>department==='all'||d.id===department).flatMap(d=>d.skills.map(name=>({name,title:d.title,url:'https://github.com/yusei21/yus/tree/main/skills/'+encodeURIComponent(d.id)+'/'+encodeURIComponent(name)}))):catalog.agents.map(name=>({name,title:'Agente especializado',url:'https://github.com/yusei21/yus/blob/main/agents/'+encodeURIComponent(name)+'.md'}));
  const matches=items.filter(i=>(i.name+' '+i.title).toLowerCase().includes(q));
  $('#results').innerHTML=`<div class="counter">${matches.length} resultado(s)</div><div class="catalog-grid">${matches.length?matches.map(i=>`<article class="catalog-card"><h3>${esc(i.name)}</h3><p>${esc(i.title)}</p><a href="${esc(i.url)}" target="_blank" rel="noreferrer">Ver no GitHub ↗</a></article>`).join(''):empty('Nada encontrado','Tente outro termo de pesquisa.')}</div>`;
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
  const unlocked=current.tasks.every(other=>other.position>=t.position||other.state==='approved');
  const providers=config.providers||[];
  const provider=providerInfo(t.provider);
  const canChoose=['pending','stopped','failed'].includes(t.state);
  const canLaunch=unlocked&&provider.configured&&(!provider.needs_workspace||Boolean(current.project.workspace))&&canChoose;
  const canApprove=unlocked&&['pending','session','stopped','generated'].includes(t.state);
  $('#detailBody').innerHTML=`<div class="dialog-header"><div><h2>${esc(t.title)}</h2><p>${esc(t.objective)} · ${esc(t.agent)}</p></div>${closeButton()}</div><span class="state ${esc(t.state)}">${esc(statusNames[t.state])}</span>${!unlocked?'<div class="detail-section"><p>Aprove as etapas anteriores para continuar.</p></div>':''}
    <div class="detail-section"><h3>Provedor de IA</h3>
      <select id="taskProvider" aria-label="Provedor de IA" ${canChoose?'':'disabled'}>${providers.map(p=>`<option value="${esc(p.id)}" ${t.provider===p.id?'selected':''}>${esc(p.name)}${p.configured?'':' — não configurado'}</option>`).join('')}</select>
      ${canChoose?'<button class="secondary sm provider-save" data-act="provider">Salvar provedor</button>':''}
      <p>${provider.configured?'Configuração disponível (a conexão será verificada na execução).':'Provedor não configurado. Veja a configuração do runtime.'}</p>
      ${t.provider==='ollama'?'<p>Geração local de texto, sem edição automática do repositório.</p>':''}
      ${(t.model||provider.model)?`<p>Modelo: <strong>${esc(t.model||provider.model)}</strong></p>`:''}
    </div>
    <div class="detail-section"><h3>Skills sugeridas</h3><div class="chips">${t.skills.map(s=>`<span class="chip">${esc(s)}</span>`).join('')}</div></div>
    <div class="detail-section"><h3>Instrução do agente</h3><pre>${esc(t.prompt)}</pre><button class="secondary sm" data-copy="${esc(t.id)}">Copiar instrução</button></div>
    ${t.session_id?`<div class="detail-section"><h3>Sessão YUS</h3><pre>${esc(t.session_id)}</pre></div>`:''}
    ${t.output?`<div class="detail-section"><h3>Última resposta da IA / runtime</h3><pre>${esc(t.output)}</pre></div>`:''}
    ${!provider.configured?'<div class="detail-section"><p>Veja as instruções de configuração pelo botão de ajuda. Você também pode executar externamente e aprovar o resultado manualmente.</p></div>':''}
    ${t.state==='uncertain'?'<div class="detail-section"><p>Confira o runtime ou servidor Ollama antes de redefinir a tarefa. Não repita a execução sem verificar.</p></div>':''}
    <div class="dialog-footer">${t.state==='session'?'<button class="secondary" data-act="refresh">Atualizar status</button><button class="secondary" data-act="stop">Interromper</button>':t.state==='running'?'<button class="secondary" data-act="refresh">Consultar resposta</button>':''}${t.state==='uncertain'?'<button class="secondary" data-act="reset">Redefinir</button>':''}${canLaunch?'<button class="secondary" data-act="launch">'+(t.provider==='ollama'?'Gerar resposta':'Iniciar sessão')+'</button>':''}${canApprove?'<button class="primary" data-act="approve">Aprovar etapa</button>':''}</div>`;
  detailDialog.dataset.task=id;if(!detailDialog.open)detailDialog.showModal();
}
function runtimeHelp(){
  $('#detailBody').innerHTML=`<div class="dialog-header"><div><h2>Provedores de IA</h2><p>Configure o provedor que deseja usar.</p></div>${closeButton()}</div><div class="detail-section"><p>Compile o binário do YUS 2.0 e configure as variáveis locais antes de iniciar o Studio. Claude Code ou Codex autenticado e o Git devem estar disponíveis.</p><pre>YUS_BINARY=/caminho/para/yus-tui YUS_WORKSPACE_ROOT=/caminho/para/projetos cargo run --locked</pre><p>Para Ollama, instale o aplicativo, execute o servidor e baixe um modelo local.</p><pre>ollama pull qwen2.5-coder:7b
OLLAMA_MODEL=qwen2.5-coder:7b cargo run --locked</pre><p>O Studio não instala agentes nem executa sem sua confirmação.</p><a href="https://github.com/yusei21/yus/tree/main/yus2" target="_blank" rel="noreferrer" class="secondary">Documentação YUS 2.0 ↗</a></div>`;
  detailDialog.showModal();
}
document.addEventListener('click',async e=>{
  const b=e.target.closest('button');if(!b)return;
  try{
    if(b.classList.contains('close'))return b.closest('dialog').close();
    if(b.id==='newTop'||b.id==='newSide'||b.hasAttribute('data-new'))return newProject();
    if(b.hasAttribute('data-example'))return newProject(true);
    if(b.id==='runtimeHelp')return runtimeHelp();
    if(b.dataset.project)return await openProject(b.dataset.project);
    if(b.dataset.view){view=b.dataset.view;await render();return;}
    if(b.dataset.tab){catalogTab=b.dataset.tab;query='';department='all';return catalogView();}
    if(b.dataset.task)return taskDetails(b.dataset.task);
    if(b.dataset.copy){const t=current.tasks.find(t=>t.id===b.dataset.copy);await navigator.clipboard.writeText(t.prompt);return toast('Instrução copiada.');}
    if(b.dataset.act){
      const verb=b.dataset.act,id=detailDialog.dataset.task;
      if(verb==='approve'&&!confirm('Confirma que revisou o resultado desta etapa e que nenhuma sessão dela ainda está executando? A aprovação é manual.'))return;
      const t=current.tasks.find(t=>t.id===id);
      const chosen=$('#taskProvider')?.value;
      if(verb==='launch'&&chosen!==t.provider){toast('Salve o provedor antes de iniciar.',true);return;}
      if(verb==='launch'&&!confirm(t.provider==='ollama'?'Enviar a instrução ao Ollama configurado? O modelo gera uma resposta de texto.':'Iniciar '+providerInfo(t.provider).name+' no worktree deste projeto? A execução pode consumir créditos do provedor.'))return;
      if(verb==='provider'&&t.state!=='pending'&&chosen!==t.provider&&!confirm('Trocar provedor limpa o resultado anterior desta etapa. Continuar?'))return;
      if(verb==='reset'&&!confirm('Você verificou que não há execução desta tarefa em andamento?'))return;
      if(verb==='stop'&&!confirm('Interromper a sessão vinculada?'))return;
      detailDialog.querySelectorAll('button').forEach(x=>x.disabled=true);
      try{await api('/api/tasks/'+id+'/'+verb,verb==='provider'?{provider:chosen}:{});toast('Etapa atualizada.');}catch(err){toast(err.message,true);}
      await reload();taskDetails(id);
    }
  }catch(err){toast(err.message,true);}
});
$('#createForm').addEventListener('submit',async e=>{
  e.preventDefault();const submit=e.target.querySelector('[type=submit]');submit.disabled=true;
  try{const p=await api('/api/projects',Object.fromEntries(new FormData(e.target)));createDialog.close();projects=await api('/api/projects');await openProject(p.id);toast('Projeto criado.');}
  catch(err){toast(err.message,true);}finally{submit.disabled=false;}
});
try{[catalog,config,projects]=await Promise.all([api('/api/catalog'),api('/api/config'),api('/api/projects')]);await render();}catch(err){content.textContent='Não foi possível carregar o workspace: '+err.message;}
