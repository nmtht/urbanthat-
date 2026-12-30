//! Opt-in installation on normal exit. The delivery mirror is not a trust anchor.
use bevy_egui::egui;
use serde_json::Value;
use std::{io::Read,fs,path::{Path,PathBuf},sync::{Mutex,mpsc},time::Duration};

const API:&str="https://api.github.com/repos/nmtht/urbanthat-";
const BRANCH:&str="feature/13b-mobility";
const MAC:bool=cfg!(target_os="macos");
const NAME:&str=if MAC{"Update-macOS-ARM64"}else{"Update-Windows-X64"};
fn version()->u64{option_env!("UT_BUILD").unwrap_or("0").parse().unwrap_or(0)}
pub fn label()->String{
    let n=version();
    format!("v{} · {}",env!("CARGO_PKG_VERSION"),if n==0{"локальная".into()}else{format!("сборка №{n}")})
}
fn supported()->bool{cfg!(any(all(target_os="macos",target_arch="aarch64"),all(target_os="windows",target_arch="x86_64")))}
#[derive(Clone,Debug)]
struct Package{build:u64,id:u64,sha:String,size:u64}
fn api(path:&str)->Result<Value,String>{
    let reply=ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).redirects(0).build()
        .get(&format!("{API}/{path}")).set("User-Agent","UrbanThat-Update").call().map_err(|e|format!("GitHub · {e}"))?;
    serde_json::from_reader(reply.into_reader().take(4_000_000)).map_err(|e|e.to_string())
}
fn package(a:&Value,build:u64,run:u64)->Option<Package>{
    let w=&a["workflow_run"];
    if a["name"]!=NAME||a["expired"]!=false||w["id"]!=run||w["head_branch"]!=BRANCH||
        w["repository_id"]!=1388884584_u64||w["head_repository_id"]!=1388884584_u64{return None}
    let sha=a["digest"].as_str()?.strip_prefix("sha256:")?;
    let size=a["size_in_bytes"].as_u64()?;
    if sha.len()!=64||!sha.bytes().all(|c|c.is_ascii_hexdigit())||!(100_000..=250_000_000).contains(&size){return None}
    Some(Package{build,id:a["id"].as_u64()?,sha:sha.into(),size})
}
fn latest()->Result<Option<Package>,String>{
    let data=api("actions/runs?branch=feature%2F13b-mobility&event=push&status=success&per_page=10")?;
    let runs=data["workflow_runs"].as_array().ok_or("Нет данных сборки")?;
    let Some(r)=runs.iter().find(|r|r["path"]==".github/workflows/native-stability.yml"&&r["event"]=="push"
        &&r["conclusion"]=="success"&&r["head_branch"]==BRANCH&&r["head_repository"]["id"]==1388884584_u64) else{return Err("Нет успешных сборок канала".into())};
    let build=r["run_number"].as_u64().ok_or("Нет номера сборки")?;
    if build<=version(){return Ok(None)}
    let run=r["id"].as_u64().ok_or("Нет номера запуска")?;
    let data=api(&format!("actions/runs/{run}/artifacts"))?;
    data["artifacts"].as_array().and_then(|list|list.iter().find_map(|a|package(a,build,run))).map(Some).ok_or("Пакет обновления недоступен".into())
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
            if supported()&&version()!=0&&!cfg!(debug_assertions)&&std::env::var_os("URBANTHAT_NO_UPDATES").is_none(){self.check();}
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
            ui.small(format!("Канал предварительных сборок · {}",label()));
            if !supported()||version()==0{ui.label("Обновление доступно в сборках Windows x64 и macOS ARM64 из GitHub Actions.");return}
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
    #[test]
    fn only_approved_packages(){
        let mut a=serde_json::json!({"id":10,"expired":false,"size_in_bytes":4000000,"digest":format!("sha256:{}","a".repeat(64)),
            "name":NAME,"workflow_run":{"id":27,"head_branch":BRANCH,"repository_id":1388884584,"head_repository_id":1388884584}});
        assert!(package(&a,12,27).is_some());
        assert!(package(&a,12,28).is_none());
        a["workflow_run"]["head_branch"]="other".into();
        assert!(package(&a,12,27).is_none());
        a["workflow_run"]["head_branch"]=BRANCH.into();
        a["digest"]="".into();
        assert!(package(&a,12,27).is_none());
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
    assert!(fs::metadata(new).unwrap().len()>100000);
    fs::remove_dir_all(root).unwrap();
}
