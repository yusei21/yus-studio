# YUS Studio 0.4.0

Workspace web local em Rust (Axum/Tokio/SQLite), com catálogo do [YUS](https://github.com/yusei21/yus), execução de agentes de código e revisão humana.

## Executar

```sh
git clone https://github.com/yusei21/yus-studio.git
cd yus-studio
cargo run --locked
```

Acesse http://127.0.0.1:4173. Se a porta estiver em uso, pare o servidor antigo ou use `env PORT=4174 cargo run --locked`.

Para usar seus próprios repositórios:

```sh
env PORT=4174 YUS_WORKSPACE_ROOT="$HOME/Documents/workspace" cargo run --locked
```

Sem a variável, o Studio cria `projects/` no diretório atual. Dados persistidos em `data/studio.sqlite` (alternativa: STUDIO_DB). Faça backup do banco antes de atualizar. As migrações preservam os projetos e registros antigos; aprovações manuais antigas sem evidência não contam como execução.

## Provedores

Abra **Provedores de IA** para detectar a instalação e atualizar o diagnóstico. A presença da CLI não garante que a conta está autenticada.

- **Codex:** instale a [CLI oficial](https://github.com/openai/codex), execute `codex login` ou `codex` no terminal e autentique. O Studio executa `codex exec --json --sandbox workspace-write` no diretório do projeto.
- **Claude Code:** instale a [CLI oficial](https://code.claude.com/docs/en/setup), execute `claude` no terminal e autentique. O Studio usa modo não interativo com `stream-json` e `acceptEdits`; permissões de ferramentas continuam aplicáveis. Não usa bypass de permissões.
- **Ollama:** instale e inicie o servidor local em modo somente local, baixe um modelo (ex.: `ollama pull qwen2.5-coder:7b`) e atualize o diagnóstico. O painel lista modelos via `/api/tags` e permite escolher o modelo por etapa. Use `OLLAMA_NO_CLOUD=1 ollama serve` para desativar recursos em nuvem. `OLLAMA_PORT` define a porta local (11434 padrão); `OLLAMA_MODEL` define preferência. Apenas gera texto, sem ferramentas; não é aceito para implementação, testes ou pipeline completo.

Não é necessário compilar o YUS 2.0 para novas execuções. O Studio reutiliza a autenticação e configurações das CLIs. Não recebe senhas nem chaves. `STUDIO_CODEX_BIN` e `STUDIO_CLAUDE_BIN` podem apontar para executáveis confiáveis, se fora do PATH. Sessões do YUS 2.0 criadas em releases anteriores ainda podem ser consultadas/interrompidas com YUS_BINARY e YUS_WORKSPACE_ROOT.

## Fluxo

1. Crie um projeto; deixe o diretório em branco para um novo workspace ou aponte uma pasta relativa sob a raiz configurada. O servidor cria o Git e um commit inicial vazio na primeira execução quando necessário. Pastas existentes não vazias sem Git são recusadas.
2. Escolha Codex ou Claude no seletor principal e clique **Executar projeto**. Confirme a execução. O pipeline inicia planejamento, arquitetura, implementação, testes, revisão e segurança sequencialmente, no mesmo repositório. Cada etapa recebe um resumo das anteriores.
3. Veja o terminal com logs atualizados a cada 1,5 s e abra **Arquivos do projeto** para ver os arquivos e estado do Git.
4. A execução deve terminar com evento de sucesso da CLI. A implementação também precisa produzir alterações de código detectáveis e a etapa de testes exige um evento de comando de teste reconhecido concluído com sucesso (ex.: cargo test, npm test, pytest). Em caso de falha, o pipeline para; confira o erro e execute novamente. Aprovações exigem execução real confirmada. Revise os resultados manualmente.
5. **Reabrir etapa** redefine a etapa e as seguintes (sem apagar arquivos no Git); use para reexecutar. Projetos antigos com aprovação manual sem execução podem ser reexecutados pelo botão principal.

O progresso de execução é separado de aprovação. A execução bem-sucedida não garante correção funcional, segurança ou que todos os testes passaram; inspecione os logs, os comandos e arquivos. A execução pode consumir créditos dos provedores. Uma etapa pode demorar até 15 minutos; Ollama até 5 minutos. Não há cancelamento de novas execuções pelo painel. Sessões interrompidas por encerramento do Studio ficam incertas e requerem verificação antes de repetir.

## Segurança e limites

- Servidor local (127.0.0.1). Não exponha à internet; não há autenticação multiusuário.
- Execute somente repositórios que você confia. Os agentes mantêm suas permissões locais; o Studio não é um sandbox adicional. Use permissões restritas nas CLIs. Nenhuma publicação remota é iniciada pelo Studio.
- O catálogo contém 71 agentes e 328 skills do YUS. Os nomes são sugestões de papéis e workflows; instale os componentes do YUS nas CLIs se quiser usar suas instruções completas.
- A visualização de arquivos limita o conteúdo a arquivos de texto dentro do repositório e ignora nomes ocultos e alguns padrões sensíveis. Não é um mecanismo de classificação de dados secretos.

## Testes

```sh
cargo test --locked
cargo build --locked
python3 test/smoke_pipeline.py
```

A integração usa fixtures locais que simulam CLI/servidor, sem contas ou download de modelos reais.

MIT. Consulte [NOTICE.md](NOTICE.md) para atribuição ao YUS original.

## Gerenciamento de projetos (0.4.0)

No painel do projeto:

- **Editar projeto** muda nome, descrição e diretório. Alterações no escopo ou diretório redefinem as etapas; o código não é removido.
- **Reiniciar pipeline** limpa os resultados das etapas e preserva os arquivos. Clique em Executar projeto para começar novamente.
- **Cancelar execução** interrompe o agente local e impede o início da próxima etapa. Alterações parciais permanecem; revise antes de continuar. No Unix, o Studio envia sinais ao grupo do processo. Processos que se desvincularam ou gerações no servidor Ollama podem continuar.
- **Excluir projeto** exige confirmar o nome. Por padrão, exclui somente o registro e histórico do Studio. A segunda opção move a pasta para `.yus-studio-trash/` dentro de `YUS_WORKSPACE_ROOT`, sem apagar permanentemente os arquivos. Restaure manualmente a pasta se necessário.
- **Abrir pasta** solicita a abertura no gerenciador de arquivos do sistema (no Linux, `xdg-open`).
- **Executar aplicativo** detecta executáveis Rust e scripts npm `dev`/`start` na raiz e nas subpastas convencionais `backend`, `frontend`, `web` e `app`. Permite instalar dependências Node separadamente, iniciar/parar processos, escolher a porta e acompanhar stdout/stderr. Revise o código antes de executá-lo. A porta é repassada por `PORT`, e para Vite também por argumento; outros aplicativos podem ignorá-la. Consulte os logs para confirmar o endereço. Os logs do aplicativo são mantidos em memória durante a sessão do Studio, enquanto os logs das etapas de IA permanecem no SQLite.

O Studio não publica o código automaticamente. A disponibilidade real do agente depende da autenticação no CLI e da conta do usuário. 
