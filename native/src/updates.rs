//! Opt-in installation on normal exit. The delivery mirror is not a trust anchor.
use bevy_egui::egui;
use serde_json::Value;
use std::{io::Read,fs,path::{Path,PathBuf},sync::{Mutex,mpsc},time::Duration};

const API:&str="https://api.github.com/repos/nmtht/urbanthat-";
// Release channel is bound to the repository and its real main workflow.
// Previous 13b-mobility installations keep their old feed; bootstrap main once.
const BRANCH:&str="main";
const WORKFLOW:&str=".github/workflows/native-stability.yml";
const RUNS:&str="actions/workflows/native-stability.yml/runs?branch=main&event=push&status=success&per_page=10";
const REPOSITORY_ID:u64=1388884584;
const LEGACY_FLOOR:u64=80;
const MAC:bool=cfg!(target_os="macos");
const NAME:&str=if MAC{"Update-macOS-ARM64"}else{"Update-Windows-X64"};
fn experimental()->bool{option_env!("UT_EXPERIMENTAL")==Some("1")}
fn version()->u64{option_env!("UT_BUILD").unwrap_or("0").parse().unwrap_or(0)}
pub fn label()->String{
    let n=version();
    let build=if n==0{if experimental(){option_env!("UT_SOURCE_REVISION").and_then(|s|s.get(..8)).unwrap_or("локальная").to_owned()}else{"локальная".into()}}else{format!("сборка №{n}")};
    format!("v{} · {} · {}",env!("CARGO_PKG_VERSION"),if experimental(){"experimental"}else{BRANCH},build)
}
pub(crate) fn build_info()->Value{
    serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"build":version(),"channel":if experimental(){"experimental"}else{BRANCH},"release":!cfg!(debug_assertions)&&!experimental(),"auto_update":can_update(),"optimized":!cfg!(debug_assertions),"source_revision":option_env!("UT_SOURCE_REVISION").unwrap_or("local")})
}
fn supported()->bool{cfg!(any(all(target_os="macos",target_arch="aarch64"),all(target_os="windows",target_arch="x86_64")))}
fn can_update()->bool{supported()&&version()>LEGACY_FLOOR&&!cfg!(debug_assertions)&&!experimental()}
#[derive(Clone,Debug)]
struct Package{build:u64,id:u64,sha:String,size:u64}
#[derive(Clone,Debug)]
struct Run{build:u64,id:u64,head:String}
fn hex(value:&str,n:usize)->bool{value.len()==n&&value.bytes().all(|c|c.is_ascii_hexdigit())}
fn api(path:&str)->Result<Value,String>{
    let reply=ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).redirects(0).build()
        .get(&format!("{API}/{path}")).set("User-Agent","UrbanThat-Update").call().map_err(|e|format!("GitHub · {e}"))?;
    serde_json::from_reader(reply.into_reader().take(4_000_000)).map_err(|e|e.to_string())
}
fn approved_run(r:&Value)->Option<Run>{
    if r["path"]!=WORKFLOW||r["event"]!="push"||r["conclusion"]!="success"||r["status"]!="completed"
        ||r["head_branch"]!=BRANCH||r["repository"]["id"]!=REPOSITORY_ID||r["head_repository"]["id"]!=REPOSITORY_ID{return None}
    let build=r["run_number"].as_u64()?;
    if build<=LEGACY_FLOOR{return None}
    let head=r["head_sha"].as_str()?;
    let id=r["id"].as_u64()?;
    if !hex(head,40)||id==0{return None}
    Some(Run{build,id,head:head.to_owned()})
}
fn package(a:&Value,run:&Run)->Option<Package>{
    let w=&a["workflow_run"];
    if a["name"]!=NAME||a["expired"]!=false||w["id"]!=run.id||w["head_branch"]!=BRANCH||
        w["head_sha"].as_str()!=Some(run.head.as_str())||
        w["repository_id"]!=REPOSITORY_ID||w["head_repository_id"]!=REPOSITORY_ID{return None}
    let sha=a["digest"].as_str()?.strip_prefix("sha256:")?;
    let size=a["size_in_bytes"].as_u64()?;
    let id=a["id"].as_u64()?;
    if !hex(sha,64)||!(100_000..=250_000_000).contains(&size)||id==0{return None}
    Some(Package{build:run.build,id,sha:sha.into(),size})
}
fn select_package(runs:&[Value],current:u64,mut artifacts:impl FnMut(u64)->Result<Value,String>)->Result<Option<Package>,String>{
    let mut approved:Vec<_>=runs.iter().filter_map(approved_run).collect();
    if approved.is_empty(){return Err("Нет успешных сборок main после прежнего канала №80".into())}
    approved.sort_by_key(|r|std::cmp::Reverse(r.build));
    let mut newer=false;
    for run in approved.iter().filter(|r|r.build>current.max(LEGACY_FLOOR)){
        newer=true;
        let data=artifacts(run.id)?;
        if let Some(pkg)=data["artifacts"].as_array().and_then(|list|list.iter().find_map(|a|package(a,run))){
            return Ok(Some(pkg))
        }
    }
    if newer{Err("Пакет обновления main недоступен. Можно скачать проверенную сборку вручную.".into())}else{Ok(None)}
}
fn latest()->Result<Option<Package>,String>{
    let data=api(RUNS)?;
    let runs=data["workflow_runs"].as_array().ok_or("Нет данных сборки")?;
    select_package(runs,version(),|id|api(&format!("actions/runs/{id}/artifacts")))
}
fn stage(base:&Path,info:&Package)->Result<PathBuf,String>{
    let dir=base.join(format!(".ut-stage-{}",crate::project::new_id()));
    let mut builder=fs::DirBuilder::new();
    #[cfg(unix)] {use std::os::unix::fs::DirBuilderExt;builder.mode(0o700);}
    builder.create(&dir).map_err(|_|"Нет прав на обновление. Переместите приложение в свою папку «Программы».")?;
    let path=dir.join("package.zip");
    let result=(||->Result<(),String>{
        let r=ureq::AgentBuilder::new().timeout(Duration::from_secs(180)).build()
            .get(&format!("https://nightly.link/nmtht/urbanthat-/actions/artifacts/{}.zip",info.id))
            .set("User-Agent","UrbanThat-Update").call().map_err(|_|"Ошибка загрузки обновления")?;
        let mut f=fs::File::create_new(&path).map_err(|e|e.to_string())?;
        let count=std::io::copy(&mut r.into_reader().take(info.size+1),&mut f).map_err(|e|e.to_string())?;
        if count!=info.size{return Err("Размер загрузки не совпадает".into())}
        f.sync_all().map_err(|e|e.to_string())?;drop(f);
        verify_and_prepare(&dir,info)
    })();
    if let Err(e)=result{let _=fs::remove_dir_all(&dir);return Err(e)}
    Ok(dir)
}
#[cfg(target_os="macos")]
fn verify_and_prepare(dir:&Path,info:&Package)->Result<(),String>{
    use std::process::Command;
    let out=Command::new("/usr/bin/shasum").current_dir(dir).args(["-a","256","package.zip"]).output().map_err(|e|e.to_string())?;
    if !out.status.success()||String::from_utf8_lossy(&out.stdout).split_whitespace().next()!=Some(info.sha.as_str()){return Err("Проверка SHA-256 не пройдена".into())}
    for path in ["package.zip","UrbanThat.zip"]{
        if !Command::new("/usr/bin/ditto").current_dir(dir).args(["-x","-k",path,"."]).status().is_ok_and(|s|s.success()){return Err("Ошибка распаковки".into())}
    }
    let build=Command::new("/usr/bin/plutil").current_dir(dir)
        .args(["-extract","CFBundleVersion","raw","UrbanThat.app/Contents/Info.plist"])
        .output().map_err(|e|e.to_string())?;
    if !build.status.success() || String::from_utf8_lossy(&build.stdout).trim().parse::<u64>().ok()!=Some(info.build){
        return Err("Номер сборки в пакете не совпадает с опубликованным".into());
    }
    if !dir.join("UrbanThat.app/Contents/MacOS/urbanthat-native").is_file()||!Command::new("/usr/bin/codesign").current_dir(dir)
        .args(["--verify","--deep","--strict","UrbanThat.app"]).status().is_ok_and(|s|s.success()){return Err("Подпись пакета повреждена".into())}
    Ok(())
}
#[cfg(target_os="windows")]
fn ps()->std::process::Command{
    use std::os::windows::process::CommandExt;
    let mut c=std::process::Command::new(PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
    c.env_remove("PSModulePath").creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-Command"]);c
}
#[cfg(target_os="windows")]
fn verify_and_prepare(dir:&Path,info:&Package)->Result<(),String>{
    let check=ps().current_dir(dir).env("UT_DIR",dir).env("UT_HASH",&info.sha).arg(r#"
        $ErrorActionPreference='Stop'
        $zip = [IO.Path]::Combine($env:UT_DIR, 'package.zip')
        $hash = [Security.Cryptography.SHA256]::Create()
        $stream = [IO.File]::OpenRead($zip)
        try { $actual = [BitConverter]::ToString($hash.ComputeHash($stream)).Replace('-','') }
        finally { $stream.Dispose(); $hash.Dispose() }
        if ($actual -ne $env:UT_HASH) {exit 1}
        [void][Reflection.Assembly]::Load('System.IO.Compression.FileSystem, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
        $archive = [IO.Compression.ZipFile]::OpenRead($zip)
        try {
            $entry = $archive.GetEntry('urbanthat-native.exe')
            if ($null -eq $entry -or $entry.Length -lt 100000) {exit 1}
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,[IO.Path]::Combine($env:UT_DIR,'urbanthat-native.exe'))
        } finally { $archive.Dispose() }
    "#).status();
    if !check.is_ok_and(|s|s.success()){return Err("Не удалось проверить SHA-256 или распаковать обновление".into())}
    Ok(())
}
#[cfg(not(any(target_os="macos",target_os="windows")))]
fn verify_and_prepare(_: &Path,_:&Package)->Result<(),String>{Err("Платформа не поддерживается".into())}
fn apply(info:&Package)->Result<(),String>{
    let exe=std::env::current_exe().map_err(|e|e.to_string())?;
    let current=if MAC{exe.ancestors().nth(3).filter(|p|p.extension().and_then(|s|s.to_str())==Some("app")).ok_or("Откройте UrbanThat.app")?}else{exe.as_path()};
    let dir=stage(current.parent().ok_or("Каталог не найден")?,info)?;
    #[cfg(target_os="macos")]
    return swap_app(current,&dir);
    #[cfg(not(target_os="macos"))]
    schedule(current,dir,std::process::id().to_string()).map(|_|())
}

// Complete the swap while errors can still be displayed. The running process
// keeps its original executable mapping even if the user subsequently presses Cmd+Q.
#[cfg(target_os="macos")]
fn swap_app(current:&Path,dir:&Path)->Result<(),String>{
    use std::{ffi::CString,os::unix::ffi::OsStrExt};
    let backup=dir.join("Previous.app");
    let path=|p:&Path| CString::new(p.as_os_str().as_bytes()).map_err(|e|e.to_string());
    let a=path(current)?;
    let b=path(&backup)?;
    fs::rename(dir.join("UrbanThat.app"),&backup).map_err(|e|e.to_string())?;
    // SAFETY: both C strings stay alive for the synchronous Darwin syscall.
    if unsafe{libc::renamex_np(a.as_ptr(),b.as_ptr(),libc::RENAME_SWAP)}!=0{
        let error=std::io::Error::last_os_error();
        let _=fs::remove_dir_all(dir);
        return Err(format!("Не удалось заменить приложение ({error}). Старая версия сохранена. Проверьте права на папку и UrbanThat.app либо перенесите его в ~/Applications."));
    }
    for file in ["package.zip","UrbanThat.zip"]{let _=fs::remove_file(dir.join(file));}
    Ok(())
}
#[cfg(not(target_os="macos"))]
fn schedule(current:&Path,dir:PathBuf,pid:String)->Result<std::process::Child,String>{
    #[cfg(target_os="windows")]
    let command=ps().env("UT_PID",pid).env("UT_CURRENT",current).env("UT_DIR",&dir).arg(r#"
        $ErrorActionPreference='Stop'
        try { [Diagnostics.Process]::GetProcessById([int]$env:UT_PID).WaitForExit() }
        catch [ArgumentException] { }
        [Threading.Thread]::Sleep(1000)
        [IO.File]::Replace([IO.Path]::Combine($env:UT_DIR,'urbanthat-native.exe'),$env:UT_CURRENT,[IO.Path]::Combine($env:UT_DIR,'previous.exe'))
        [IO.File]::Delete([IO.Path]::Combine($env:UT_DIR,'package.zip'))
    "#).spawn();
    #[cfg(not(any(target_os="macos",target_os="windows")))]
    let command:std::io::Result<std::process::Child>={let _=(pid,current);Err(std::io::Error::other("Платформа не поддерживается"))};
    command.map_err(|e|{let _=fs::remove_dir_all(&dir);e.to_string()})
}
enum ResultMsg{Check(Result<Option<Package>,String>),Install(Result<(),String>)}
#[derive(Default)]
pub struct Updates{
    pub open:bool,started:bool,ready:bool,status:String,
    job:Option<Mutex<mpsc::Receiver<ResultMsg>>>,next:Option<Package>,
}
impl Updates{
    fn work(&mut self,task:impl FnOnce()->ResultMsg+Send+'static){
        let (tx,rx)=mpsc::channel();self.job=Some(Mutex::new(rx));
        std::thread::spawn(move||{let _=tx.send(task());});
    }
    fn check(&mut self){
        self.status="Проверка GitHub…".into();
        self.work(||ResultMsg::Check(latest()));
    }
    pub fn tick(&mut self,ctx:&egui::Context){
        if !self.started{
            self.started=true;
            if can_update()&&std::env::var_os("URBANTHAT_NO_UPDATES").is_none(){self.check();}
        }
        let result=self.job.as_ref().and_then(|r|match r.lock().ok()?.try_recv(){
            Ok(m)=>Some(m),Err(mpsc::TryRecvError::Disconnected)=>Some(ResultMsg::Check(Err("Проверка прервана".into()))),_=>None
        });
        if let Some(msg)=result{
            self.job=None;
            match msg{
                ResultMsg::Check(Ok(p))=>{
                    self.next=p;
                    if let Some(p)=&self.next{self.open=true;self.status=format!("Новая сборка №{} · {:.1} МБ",p.build,p.size as f64/1e6);}
                    else{self.status="Установлена актуальная сборка".into();}
                }
                ResultMsg::Check(Err(e))|ResultMsg::Install(Err(e))=>self.status=e,
                ResultMsg::Install(Ok(()))=>{self.ready=true;self.status=if MAC{format!("Сборка №{} установлена. Сохраните проект, нажмите ⌘Q и откройте UrbanThat снова.",self.next.as_ref().unwrap().build)}else{"Пакет проверен. Сохраните проект и закройте редактор. Через несколько секунд можно открыть его снова.".into()};}
            }
        }
        if self.job.is_some(){ctx.request_repaint_after(Duration::from_millis(300));}
        if !self.open{return}
        let mut visible=true;
        egui::Window::new("Обновления Urban That").open(&mut visible).resizable(false).show(ctx,|ui|{
            ui.set_max_width(360.);
            ui.small(format!("Стабильный канал · {}",label()));
            if !can_update(){ui.label("Автообновление main доступно после однократной установки проверенной release-сборки Windows x64 или macOS ARM64 с номером выше 80 из GitHub Actions.");return}
            ui.label(&self.status);
            if self.ready{return}
            if self.job.is_some(){ui.spinner();return}
            if let Some(info)=self.next.clone(){
                ui.small("Загрузка с nightly.link. Контрольная сумма SHA-256 сверяется с GitHub. Предыдущая версия останется рядом с приложением.");
                if ui.button(if MAC{"Установить и применить при следующем запуске"}else{"Обновить при выходе"}).clicked(){
                    self.status="Загрузка и проверка пакета… Не закрывайте редактор до подтверждения.".into();
                    self.work(move||ResultMsg::Install(apply(&info)));
                }
            }
            if ui.button("Проверить обновления").clicked(){self.check();}
        });
        self.open=visible;
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn run(build:u64,id:u64)->Value{serde_json::json!({
        "id":id,"run_number":build,"path":WORKFLOW,"event":"push",
        "status":"completed","conclusion":"success","head_branch":BRANCH,
        "head_sha":"a".repeat(40),
        "repository":{"id":REPOSITORY_ID},"head_repository":{"id":REPOSITORY_ID}
    })}
    fn artifact(run:&Run)->Value{serde_json::json!({"id":10,"expired":false,"size_in_bytes":4000000,
        "digest":format!("sha256:{}","a".repeat(64)),"name":NAME,
        "workflow_run":{"id":run.id,"head_branch":BRANCH,"head_sha":run.head,
        "repository_id":REPOSITORY_ID,"head_repository_id":REPOSITORY_ID}
    })}
    #[test]fn identity_matches_compile_time_build(){
        let identity=build_info();
        assert_eq!(identity["channel"],if experimental(){"experimental"}else{"main"});assert_eq!(identity["build"],version());
        assert_eq!(identity["release"],!cfg!(debug_assertions)&&!experimental());assert_eq!(identity["auto_update"],can_update());
    }
    #[test]fn main_channel_only_and_monotonic_floor(){
        assert!(approved_run(&run(80,27)).is_none());
        assert!(approved_run(&run(81,27)).is_some());
        for (field,wrong) in [
            ("path","other.yml"),("event","workflow_dispatch"),("status","in_progress"),
            ("conclusion","failure"),("head_branch","feature/13b-mobility"),("head_sha","bad")
        ]{let mut r=run(81,27);r[field]=wrong.into();assert!(approved_run(&r).is_none(),"{field}");}
        let mut r=run(81,27);r["repository"]["id"]=1.into();assert!(approved_run(&r).is_none());
        let mut r=run(81,27);r["head_repository"]["id"]=1.into();assert!(approved_run(&r).is_none());
    }
    #[test]fn only_approved_packages(){
        let r=approved_run(&run(81,27)).unwrap();
        assert!(package(&artifact(&r),&r).is_some());
        for (field,wrong) in [("head_branch","other"),("head_sha","b")]{let mut a=artifact(&r);a["workflow_run"][field]=wrong.into();assert!(package(&a,&r).is_none());}
        let mut a=artifact(&r);a["workflow_run"]["id"]=28.into();assert!(package(&a,&r).is_none());
        let mut a=artifact(&r);a["workflow_run"]["head_repository_id"]=1.into();assert!(package(&a,&r).is_none());
        let mut a=artifact(&r);a["digest"]="".into();assert!(package(&a,&r).is_none());
        let mut a=artifact(&r);a.as_object_mut().unwrap().remove("digest");assert!(package(&a,&r).is_none());
        let mut a=artifact(&r);a["digest"]=format!("sha256:{}","z".repeat(64)).into();assert!(package(&a,&r).is_none());
        let mut a=artifact(&r);a["expired"]=true.into();assert!(package(&a,&r).is_none());
        let mut a=artifact(&r);a["size_in_bytes"]=250_000_001_u64.into();assert!(package(&a,&r).is_none());
        let mut a=artifact(&r);a["size_in_bytes"]=99_999_u64.into();assert!(package(&a,&r).is_none());
        let mut a=artifact(&r);a["id"]=0.into();assert!(package(&a,&r).is_none());
        for name in ["UrbanThat-MCP-Windows-X64","UrbanThat-Windows-X64","UrbanThat-macOS-ARM64","Update-Windows-ARM64"]{
            let mut a=artifact(&r);a["name"]=name.into();assert!(package(&a,&r).is_none());
        }
    }
    #[test]fn discovery_skips_unavailable_untrusted_and_never_downgrades(){
        let mut other=run(999,99);other["head_branch"]="feature/14j-mcp-ai".into();
        let runs=[run(81,21),other,run(83,23),run(82,22),run(80,20)];
        let answer=|id|{
            let r=approved_run(&run(id+60,id)).unwrap();
            let mut a=artifact(&r);
            if id==23{a["expired"]=true.into();}
            Ok(serde_json::json!({"artifacts":[a]}))
        };
        let latest=select_package(&runs,81,answer).unwrap().unwrap();
        assert_eq!(latest.build,82);assert_eq!(latest.id,10);
        assert!(select_package(&runs,83,|_|panic!("no downgrade")).unwrap().is_none());
        assert!(select_package(&runs,82,answer).is_err());
        assert!(select_package(&[run(80,20)],0,|_|panic!("legacy never selected")).is_err());
    }
}

#[test]
#[cfg(any(target_os="macos",target_os="windows"))]
fn packaged_update_exchange(){
    let Ok(sha)=std::env::var("UT_VERIFY_UPDATE") else{return};
    let root=std::env::temp_dir().join(format!("urbanthat exchange {}",crate::project::new_id()));
    let dir=root.join("stage");
    fs::create_dir_all(&dir).unwrap();
    fs::copy("test-update.zip",dir.join("package.zip")).unwrap();
    let mut pkg=Package{build:version(),id:1,size:1,sha:"0".repeat(64)};
    assert!(verify_and_prepare(&dir,&pkg).is_err());
    pkg.sha=sha;
    verify_and_prepare(&dir,&pkg).unwrap();
    let current=root.join(if MAC{"UrbanThat.app"}else{"urbanthat-native.exe"});
    if MAC{fs::create_dir(&current).unwrap();fs::write(current.join("before"),"old").unwrap();}
    else{fs::write(&current,"old").unwrap();}
    #[cfg(target_os="macos")]
    {
        let bin=current.join("Contents/MacOS");
        fs::create_dir_all(&bin).unwrap();
        let executable=bin.join("urbanthat-native");
        fs::copy("/bin/sleep",&executable).unwrap();
        let mut running=std::process::Command::new(&executable).arg("20").spawn().unwrap();
        swap_app(&current,&dir).unwrap();
        assert!(running.try_wait().unwrap().is_none());
        running.kill().unwrap();
        running.wait().unwrap();
        assert_eq!(fs::read_to_string(dir.join("Previous.app/before")).unwrap(),"old");
        assert!(std::process::Command::new("/usr/bin/codesign").args(["--verify","--deep","--strict"]).arg(&current).status().unwrap().success());
    }
    #[cfg(target_os="windows")]
    assert!(schedule(&current,dir.clone(),"2147483646".to_owned()).unwrap().wait().unwrap().success());
    let saved=dir.join(if MAC{"Previous.app/before"}else{"previous.exe"});
    assert_eq!(fs::read_to_string(saved).unwrap(),"old");
    let new=if MAC{current.join("Contents/MacOS/urbanthat-native")}else{current};
    assert!(fs::metadata(&new).unwrap().len()>100000);
    let output=std::process::Command::new(&new).arg("--build-info").output().expect("launch packaged build-info");
    assert!(output.status.success());
    let identity:Value=serde_json::from_slice(&output.stdout).expect("packaged build info JSON");
    assert_eq!(identity["build"],version());
    assert_eq!(identity["channel"],BRANCH);
    assert_eq!(identity["release"],true);
    assert_eq!(identity["auto_update"],true);
    fs::remove_dir_all(root).unwrap();
}
