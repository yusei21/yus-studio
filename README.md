# YUS Studio

Workspace web local para transformar uma ideia em um plano de desenvolvimento com agentes e skills do [YUS](https://github.com/yusei21/yus).

**MVP 0.2.0** — aplicação Rust (Axum + Tokio) com SQLite embutido e interface responsiva em HTML, CSS e JavaScript. Não precisa de Node.js, Python, servidor de banco ou chave de API para o modo de planejamento.

## Executar

Instale o Rust estável com [rustup](https://rustup.rs/), então execute:

```sh
git clone https://github.com/yusei21/yus-studio.git
cd yus-studio
cargo run --locked
```

Abra **http://127.0.0.1:4173**. Crie um projeto (ou use o exemplo) e confira seis etapas: planejamento, arquitetura, implementação, testes, revisão e segurança. Cada tarefa inclui agente, skills, seletor de provedor e instrução pronta para copiar. As etapas são aprovadas manualmente em ordem; a aprovação registra uma decisão humana, não uma execução de IA.

- Projetos, tarefas e histórico são persistidos em `data/studio.sqlite`.
- Catálogo pesquisável: snapshot com 71 agentes e 328 skills, organizado nos 18 departamentos do YUS. Os links abrem os arquivos originais.
- O servidor escuta apenas em 127.0.0.1. Não exponha à internet nem use como servidor multiusuário: não há autenticação.
- Porta alternativa: `PORT=8080 cargo run --locked`; banco alternativo: `STUDIO_DB=/caminho/studio.sqlite cargo run --locked`.

## Provedores de IA

Em **Detalhes** de cada etapa, selecione o provedor e clique em **Salvar provedor**. A seleção é guardada no SQLite. Bancos da versão 0.1 são migrados automaticamente e mantêm Claude Code como padrão.

| Provedor | Integração | Resultado |
|---|---|---|
| Claude Code | CLI YUS 2.0 | Sessão de agente, worktree e status |
| OpenAI Codex | CLI YUS 2.0 | Sessão de agente, worktree e status |
| Ollama | API HTTP local | Resposta textual, armazenada na etapa |

### Claude Code e Codex via YUS 2.0

O [runtime YUS 2.0](https://github.com/yusei21/yus/tree/main/yus2) precisa ser instalado separadamente. O Studio não inclui o runtime Rust upstream nem credenciais do provedor.

1. Clone o repositório original, configure Claude Code ou Codex (CLI instalado e autenticado) e o YUS conforme a documentação upstream. Compile o runtime:

   ```sh
   git clone https://github.com/yusei21/yus.git
   cd yus/yus2
   cargo build --locked
   ```

2. Configure o Studio com os caminhos absolutos do executável e de uma pasta que contém seus repositórios Git:

   ```sh
   cd /caminho/para/yus-studio
   YUS_BINARY=/caminho/para/yus/yus2/target/debug/yus-tui \
   YUS_WORKSPACE_ROOT=/caminho/para/meus-projetos \
   cargo run --locked
   ```

3. Crie um projeto com o diretório relativo de um repositório Git existente dentro de YUS_WORKSPACE_ROOT. Abra a primeira etapa, selecione Claude Code ou Codex, salve o provedor, revise a instrução e clique em **Iniciar sessão**. O Studio chama `start --task … --agent claude --worktree` ou `start --task … --agent codex --worktree`, guarda o ID real retornado pelo YUS e permite consultar `status` e solicitar `stop`. O status e a saída são exibidos nos detalhes.
4. Confira a sessão e o código produzido antes de aprovar a etapa. Em caso de início incerto, confira o terminal do YUS antes de redefinir a tarefa. A execução pode consumir créditos do provedor.

As chamadas utilizam argumentos estruturados, sem shell, e o caminho de trabalho é canonicalizado e limitado à pasta configurada. O Studio não publica alterações remotas. O YUS continuará responsável pela autenticação, configuração, permissões, sessões e worktrees de seus agentes.

### Ollama (modelo local)

1. Instale [Ollama](https://ollama.com/) e inicie o daemon em modo somente local (se já estiver em execução, configure e reinicie-o):

   ```sh
   OLLAMA_NO_CLOUD=1 ollama serve
   ```

2. Em outro terminal, baixe um modelo compatível com seu computador. Exemplo:

   ```sh
   ollama pull qwen2.5-coder:7b
   ```

3. Inicie o Studio:

   ```sh
   OLLAMA_MODEL=qwen2.5-coder:7b cargo run --locked
   ```

4. Selecione **Ollama (local)** em uma etapa, salve e clique em **Gerar resposta**. Não é necessário um diretório Git. A geração roda em segundo plano; clique em **Consultar resposta** para ver o resultado e aprová-lo manualmente.

O Studio usa `POST http://127.0.0.1:11434/api/generate`, sem proxy ou redirecionamento, com o modelo configurado no servidor. Para outro porto local, utilize `OLLAMA_PORT`. Não solicita download automático nem exige API key. Configure o próprio daemon em modo somente local para evitar modelos em nuvem (veja [FAQ do Ollama](https://docs.ollama.com/faq)). A geração tem limite de cinco minutos e até 4096 tokens previstos; não é cancelável pelo painel. O Ollama funciona como assistente textual: ele não lê o repositório, não roda comandos, não modifica arquivos e não executa as skills do YUS automaticamente. As respostas precisam de revisão humana.

**Limites:** a integração usa a CLI upstream alpha e um agente por etapa, não um swarm autônomo. Não interpreta automaticamente os resultados do agente, não mede tokens/custos, não faz deploy, não sincroniza commits com GitHub. Atualização de status e validação de resultados são manuais; etapas podem ser aprovadas sem execução real no modo manual. O endpoint local não é um sandbox para o agente, que conserva as permissões do ambiente onde é executado.

## Arquitetura

```text
public/            Painel web estático (servido pelo binário Rust)
src/main.rs        Servidor HTTP, API e verificação de origem
src/store.rs       Persistência SQLite e auditoria
src/workflow.rs    Plano, agentes e skills
src/runtime.rs     Adaptadores CLI YUS 2.0 e HTTP Ollama
src/catalog.json   Snapshot do catálogo de origem
.github/workflows  CI de build e testes
```

## Testes

```sh
cargo test --locked
cargo build --locked
```

Os testes usam uma CLI YUS simulada para validar os argumentos do Codex e um servidor HTTP local de teste para verificar o protocolo Ollama. Não exigem conta, chave de API nem download de modelos.

## Licença e atribuição

MIT. O catálogo foi derivado de `manifests/skill-departments.json` e dos nomes de arquivos da pasta `agents/` de [yusei21/yus](https://github.com/yusei21/yus). Consulte [NOTICE.md](NOTICE.md) e o [NOTICE upstream](https://github.com/yusei21/yus/blob/main/NOTICE.md).
