"""End-to-end smoke test with fake local CLI, no accounts or API calls."""
import json, os, pathlib, socket, subprocess, tempfile, time, urllib.request, urllib.error
import http.server, threading

def run():
    binary = pathlib.Path("target/debug/yus-studio").resolve()
    with tempfile.TemporaryDirectory() as temp:
        root = pathlib.Path(temp)
        fake = root / "fake-codex"
        fake.write_text("""#!/usr/bin/env python3
import json, pathlib, sys, time
if '--version' in sys.argv:
 print('codex fixture 1');sys.exit(0)
assert sys.argv[1:5] == ['exec','--json','--sandbox','workspace-write']
prompt=sys.argv[-1]
print(json.dumps({'type':'turn.started'}),flush=True)
if 'CANCEL_FIXTURE' in prompt: time.sleep(30)
if 'Papel: code-architect' in prompt and 'Nesta etapa, implemente' in prompt:
 pathlib.Path('src').mkdir(exist_ok=True)
 pathlib.Path('src/main.rs').write_text('fn main() { println!("ok"); }')
if 'Nesta etapa, execute os testes reais' in prompt:
 print(json.dumps({'type':'item.completed','item':{'type':'command_execution','command':'cargo test','exit_code':0}}),flush=True)
print(json.dumps({'type':'item.completed','item':{'type':'agent_message','text':'Fixture result'}}),flush=True)
print(json.dumps({'type':'turn.completed'}),flush=True)
""")
        fake.chmod(0o700)
        claude = root / "fake-claude"
        claude.write_text("""#!/usr/bin/env python3
import json, sys
if '--version' in sys.argv:
 print('claude fixture 1');sys.exit(0)
assert sys.argv[1:7] == ['-p','--output-format','stream-json','--verbose','--permission-mode','acceptEdits']
print(json.dumps({'type':'result','subtype':'success','is_error':False,'result':'Claude fixture result'}))
""")
        claude.chmod(0o700)
        class Ollama(http.server.BaseHTTPRequestHandler):
            def log_message(self,*args):pass
            def reply(self,data):
                payload=json.dumps(data).encode();self.send_response(200);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(payload)));self.end_headers();self.wfile.write(payload)
            def do_GET(self):
                assert self.path=='/api/tags';self.reply({'models':[{'name':'fixture:local'}]})
            def do_POST(self):
                b=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
                assert self.path=='/api/generate' and b['model']=='fixture:local' and b['stream'] is False
                self.reply({'done':True,'response':'Ollama fixture result'})
        ollama=http.server.ThreadingHTTPServer(('127.0.0.1',0),Ollama)
        threading.Thread(target=ollama.serve_forever,daemon=True).start()
        with socket.socket() as sock:
            sock.bind(("127.0.0.1",0));port=sock.getsockname()[1]
        ws=root/"workspaces"
        env={**os.environ,"PORT":str(port),"STUDIO_DB":str(root/"test.sqlite"),
             "YUS_WORKSPACE_ROOT":str(ws),"STUDIO_CODEX_BIN":str(fake),"STUDIO_CLAUDE_BIN":str(claude), "OLLAMA_PORT":str(ollama.server_port)}
        server=subprocess.Popen([str(binary)],env=env,stdout=subprocess.DEVNULL)
        opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
        def request(path,body=None):
            req=urllib.request.Request(f"http://127.0.0.1:{port}"+path,data=json.dumps(body).encode() if body is not None else None,headers={"Content-Type":"application/json"})
            try:
                with opener.open(req,timeout=6) as response:return response.status,json.load(response)
            except urllib.error.HTTPError as error:return error.code,json.load(error)
        try:
            for _ in range(80):
                try:request("/api/projects");break
                except OSError:time.sleep(.1)
            else:raise RuntimeError("server did not start")
            assert request("/api/projects",{"name":"bad","brief":"test","workspace":"../escape"})[0]==400
            status,p=request("/api/projects",{"name":"DevHub","brief":"Faça um app Rust"})
            assert status==201 and p["workspace"]
            path="/api/projects/"+p["id"]
            _,data=request(path)
            first=data["tasks"][0]["id"]
            assert request("/api/tasks/"+first+"/approve",{})[0]==409
            assert request(path+"/run",{"provider":"codex"})[0]==200
            for _ in range(100):
                _,data=request(path)
                if not data["active"]:break
                time.sleep(.1)
            else:raise RuntimeError("pipeline timed out")
            assert len(data["tasks"])==6
            assert all(t["verified"] and t["state"]=="generated" for t in data["tasks"]),data
            assert (ws / p["workspace"] / ".git").is_dir()
            assert "src/main.rs" in request(path+"/files")[1]["files"]
            assert "fn main()" in request(path+"/preview?path=src/main.rs")[1]["content"]
            assert request(path+"/preview?path=../test.sqlite")[0]==502
            assert request("/api/tasks/"+first+"/approve",{})[1]["state"]=="approved"
            assert request("/api/tasks/"+first+"/reopen",{})[0]==200
            assert all(t["state"]=="pending" and not t["verified"] for t in request(path)[1]["tasks"])
            assert (ws / p["workspace"] / "src/main.rs").exists()
            # Second run cannot pass implementation if no code changes.
            assert request(path+"/run",{"provider":"codex"})[0]==200
            for _ in range(100):
                _,data=request(path)
                if not data["active"]:break
                time.sleep(.1)
            assert data["tasks"][2]["state"]=="failed",data
            assert data["tasks"][3]["state"]=="pending",data
            _,cfg=request("/api/config")
            assert all(x['configured'] for x in cfg['providers'])
            # Exercise a genuine non-interactive Claude invocation and an Ollama HTTP response.
            _,p2=request("/api/projects",{"name":"Mix","brief":"Plano e arquitetura"})
            path2="/api/projects/"+p2["id"]
            _,mix=request(path2)
            one,two=mix['tasks'][:2]
            assert request("/api/tasks/"+one['id']+"/launch",{})[0]==200
            for _ in range(100):
                _,mix=request(path2)
                if not mix['active']:break
                time.sleep(.1)
            assert mix['tasks'][0]['verified'] and 'Claude fixture result' in mix['tasks'][0]['output']
            assert request("/api/tasks/"+two['id']+"/provider",{"provider":"ollama"})[0]==200
            assert request("/api/tasks/"+two['id']+"/launch",{"model":"fixture:local"})[0]==200
            for _ in range(100):
                _,mix=request(path2)
                if not mix['active']:break
                time.sleep(.1)
            assert mix['tasks'][1]['verified'] and 'Ollama fixture result' in mix['tasks'][1]['output']
            # Management: edit regenerates prompts; restart preserves files.
            assert request(path+"/manage",{"action":"edit","name":"DevHub2","brief":"Novo escopo","workspace":p["workspace"],"reset_confirmed":True})[0]==200
            _,data=request(path)
            assert data["project"]["name"]=="DevHub2" and all("Novo escopo" in t["prompt"] for t in data["tasks"])
            assert request(path+"/manage",{"action":"restart","confirmed":True})[0]==200
            assert (ws/p["workspace"]/"src/main.rs").exists()
            # Start a real minimal Rust app (no dependencies) and stop it.
            app_root=ws/p["workspace"]
            (app_root/"Cargo.toml").write_text('[package]\nname="fixture-app"\nversion="0.1.0"\nedition="2021"\n')
            (app_root/"src/main.rs").write_text('fn main(){println!("app fixture running");std::thread::sleep(std::time::Duration::from_secs(30));}')
            with socket.socket() as sock:
                sock.bind(("127.0.0.1",0)); app_port=sock.getsockname()[1]
            assert request(path+"/app")[1]["profiles"][0]["id"]=="root-rust"
            assert request(path+"/app",{"action":"start","profile":"root-rust","port":app_port,"confirmed":True})[0]==200
            for _ in range(100):
                app=request(path+"/app")[1]["profiles"][0]
                if "app fixture running" in app["logs"]:break
                time.sleep(.1)
            else:raise RuntimeError(app)
            assert request(path+"/manage",{"action":"delete","confirmation":"DevHub2"})[0]==409
            assert request(path+"/app",{"action":"stop","profile":"root-rust"})[0]==200
            for _ in range(100):
                app=request(path+"/app")[1]["profiles"][0]
                if app["state"]=="stopped":break
                time.sleep(.1)
            else:raise RuntimeError(app)
            assert request(path+"/manage",{"action":"delete","confirmation":"wrong"})[0]==400
            status,deleted=request(path+"/manage",{"action":"delete","confirmation":"DevHub2","move_files":True})
            assert status==200 and pathlib.Path(deleted["trash"],"src/main.rs").exists() and not app_root.exists()
            assert request(path)[0]==404
            # Record-only deletion preserves local files.
            assert request(path2+"/manage",{"action":"delete","confirmation":"Mix"})[0]==200
            assert (ws/p2["workspace"]).is_dir()
            _,p3=request("/api/projects",{"name":"Cancel","brief":"CANCEL_FIXTURE"})
            path3="/api/projects/"+p3["id"]
            assert request(path3+"/run",{"provider":"codex"})[0]==200
            for _ in range(100):
                _,d=request(path3)
                if d["tasks"][0]["state"]=="running":break
                time.sleep(.05)
            assert request(path3+"/manage",{"action":"cancel"})[0]==200
            for _ in range(100):
                _,d=request(path3)
                if not d["active"]:break
                time.sleep(.1)
            assert d["tasks"][0]["state"]=="stopped" and not d["tasks"][0]["verified"]
            assert d["tasks"][1]["state"]=="pending"
            print("Management, real Rust app launch, cancellation and recoverable deletion OK.")
            print("Claude CLI and Ollama HTTP fixtures OK.")
            print("Pipeline OK: detected CLI, auto Git, real subprocess transport, six stages, logs, preview, approval, reopen and failure gate.")
        finally:server.terminate();server.wait(timeout=10);ollama.shutdown();ollama.server_close()
if __name__=="__main__":run()
