mod history;
mod storage;
use super::*;
use bevy_egui::egui;
use std::{path::{Path,PathBuf},io::Write,collections::VecDeque,sync::atomic::{AtomicU64,Ordering}};
static NEXT_ID:AtomicU64=AtomicU64::new(1);
pub fn new_id()->u64{
    let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
    let mut previous=NEXT_ID.load(Ordering::Relaxed);
    loop{let next=now.max(previous.saturating_add(1));match NEXT_ID.compare_exchange_weak(previous,next,Ordering::Relaxed,Ordering::Relaxed){Ok(_)=>return next,Err(v)=>previous=v}}
}
const VERSION:u32=2;
#[derive(Clone,serde::Serialize,serde::Deserialize)]
struct ProjectData{#[serde(default)] rings:Vec<RingRecord>,#[serde(default)] albums:crate::publishing::Library,#[serde(default)] views:crate::views::Book,#[serde(default)] link:crate::territory::Link,#[serde(default)] terrain:TerrainProject,#[serde(default)] junction_edits:Vec<JunctionEdit>,version:u32,streets:Vec<Street>,planning:PlanningData,environment:Environment,origin:Option<[f64;2]>,hour:f32,night_gain:f32,quality:u8,default_profile:Profile}
impl ProjectData{
    fn capture(streets:&StreetEditor,plan:&Planning,env:&Environment,import:&ImportState)->Self{let mut data=Self::capture_unretained(streets,plan,env,import);data.planning.retain_phases(&data.streets);data}
    // The asynchronous history worker prunes its own immutable snapshot; callers
    // that need immediate canonical bytes still use capture() above.
    fn capture_unretained(streets:&StreetEditor,plan:&Planning,env:&Environment,import:&ImportState)->Self{let planning=plan.snapshot();Self{rings:streets.rings.clone(),albums:import.albums.clone(),views:import.views.clone(),link:import.link.clone(),terrain:import.terrain.clone(),junction_edits:streets.junction_edits.clone(),version:if planning.visual_schema(){6}else if plan.wiki.as_ref().is_some_and(|b|b.sync.is_some()){5}else if plan.wiki.is_some(){4}else if plan.simulation_inputs.is_some(){3}else{VERSION},streets:streets.streets.clone(),planning,environment:env.clone(),origin:import.origin,hour:streets.hour,night_gain:streets.night_gain,quality:streets.quality,default_profile:streets.default_profile.clone()}}
    fn apply(self,streets:&mut StreetEditor,plan:&mut Planning,env:&mut Environment,import:&mut ImportState){streets.replace(self.streets);streets.rings=self.rings;streets.junction_edits=self.junction_edits;plan.restore(self.planning);*env=self.environment;streets.season=env.season;streets.hour=self.hour;streets.shown_hour=self.hour;streets.quality=self.quality.min(2);streets.night_gain=self.night_gain;streets.default_profile=self.default_profile;import.albums=self.albums;import.views=self.views;import.link=self.link;import.origin=self.origin;import.terrain=self.terrain;import.terrain_revision=import.terrain_revision.wrapping_add(1);streets.dirty=true;plan.dirty=true;}
    fn decode(bytes:&[u8])->Result<Self,String>{
        let mut d:Self=serde_json::from_slice(bytes).map_err(|e|e.to_string())?;
        if d.version==1 { d.version=VERSION; } // v1 optional fields use serde defaults.
        if d.version!=VERSION&&d.version!=3&&d.version!=4&&d.version!=5&&d.version!=6{return Err(format!("Версия проекта {} не поддерживается",d.version))}
        if d.planning.wiki.as_ref().is_some_and(|b|b.sync.is_some())&&!matches!(d.version,5|6){return Err("Синхронизация Wiki требует версию проекта 5 или 6".into())}if d.planning.wiki.is_some()&&!matches!(d.version,4|5|6){return Err("Wiki требует версию проекта 4 или новее".into())}if d.planning.visual_schema()&&d.version<6{return Err("Объекты визуального редактора требуют версию проекта 6".into())}
        if !d.terrain.valid()||d.quality>2||d.environment.season>3||d.environment.weather>3||!d.hour.is_finite()||!d.default_profile.valid()||d.streets.iter().any(|s|s.points.len()<2||s.points.iter().any(|p|!p.is_finite())||!s.profile.valid()||s.source.as_ref().is_some_and(|x|!x.valid())){return Err("Ошибка настроек или геометрии улиц".into())}
        let mut junction_ids = std::collections::BTreeSet::new();
        if d.junction_edits.iter().any(|edit| !edit.valid() || !junction_ids.insert(edit.id)) {
            return Err("Ошибка настроек перекрёстка".into());
        }
        d.albums.validate()?;d.views.validate()?;d.planning.validate()?;d.planning.validate_phases(&d.streets)?;let mut ids=d.planning.object_ids();ids.extend(d.streets.iter().map(|s|s.id));let mut seen=std::collections::BTreeSet::new();if ids.iter().any(|&id|id==0||id==u64::MAX||!seen.insert(id)){return Err("Повторяющиеся или неверные коды объектов".into())}if let Some(max)=ids.into_iter().chain(junction_ids).max(){NEXT_ID.fetch_max(max,Ordering::Relaxed);}
        Ok(d)
    }
}
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum ProjectAction{Save,Open,New,Recover,Undo,Redo,Close}
type HistoryBytes=std::sync::Arc<Vec<u8>>;
struct RecoveryWorker{bytes:HistoryBytes,rx:std::sync::Mutex<std::sync::mpsc::Receiver<Result<(),String>>>}
// History snapshots are admitted only by explicit UI/model revisions, not an idle timer.
// Serialization and delta construction are bounded to one worker; a pending file/undo action
// waits asynchronously for the latest completed snapshot, so no edit can be lost.
#[derive(Clone,PartialEq)]
struct HistoryStamp{streets:u64,model:u64,district:u64,terrain:u64,origin:Option<[f64;2]>,quality:u8,hour:u32,gain:u32,season:u8,weather:u8,link:u64}
impl HistoryStamp{fn capture(streets:&StreetEditor,plan:&Planning,env:&Environment,import:&ImportState)->Self{Self{streets:streets.revision,model:plan.model_revision,district:plan.district_revision,terrain:import.terrain_revision,origin:import.origin,quality:streets.quality,hour:streets.hour.to_bits(),gain:streets.night_gain.to_bits(),season:env.season,weather:env.weather,link:import.link.history_hint()}}}
struct SnapshotResult{bytes:Vec<u8>,change:Option<history::Change>,dirty:bool}
enum ReplayData{Full(Box<ProjectData>),Metadata(planning::PlanningMetadata)}
struct ReplayResult{data:ReplayData,bytes:Vec<u8>,forward:bool,dirty:bool}
struct ReplayWorker{rx:std::sync::Mutex<std::sync::mpsc::Receiver<Result<ReplayResult,String>>>}
struct SnapshotWorker{rx:std::sync::Mutex<std::sync::mpsc::Receiver<Result<SnapshotResult,String>>>}
#[derive(Default)]struct HistoryGate{stamp:Option<HistoryStamp>,pending:bool,flush:Option<ProjectAction>,capture_active:bool}
impl HistoryGate{
    fn hint(&mut self){self.pending=true;}
    fn revision(&mut self,s:HistoryStamp){if self.stamp.as_ref()!=Some(&s){self.stamp=Some(s);self.pending=true;}}
    fn flush(&mut self,a:Option<ProjectAction>){if a!=self.flush{self.flush=a;if a.is_some(){self.pending=true;}}}
    fn ready(&self,initial:bool,busy:bool,dragging:bool,now:f32,check:f32)->bool{!busy&&!self.capture_active&&(!dragging||self.flush.is_some())&&(initial||self.pending&&(now>=check||self.flush.is_some()))}
    fn begin(&mut self){self.pending=false;}
}
#[derive(Resource)]
pub struct ProjectSession{pub note_dirty:bool,resume:Option<(ProjectAction,Option<String>)>,discard:bool,overwrite:bool,recovery_id:u64,recoveries:Vec<PathBuf>,pub path:String,open_fit:Option<(Vec2,f32)>,pub open:bool,pub dialog_action:ProjectAction,dialog_path:String,path_error:String,pending_path:Option<String>,pub autosave:bool,pub message:String,pub request:Option<ProjectAction>,pub history_open:bool,undo:VecDeque<std::sync::Arc<history::Change>>,redo:Vec<std::sync::Arc<history::Change>>,current:Option<HistoryBytes>,saved:Option<HistoryBytes>,last_recovery:Option<HistoryBytes>,check_at:f32,autosave_at:f32,pub dirty:bool,pub confirm:Option<ProjectAction>,recovery_worker:Option<RecoveryWorker>,snapshot_worker:Option<SnapshotWorker>,replay_worker:Option<ReplayWorker>,history_gate:HistoryGate}
impl Default for ProjectSession{fn default()->Self{Self{note_dirty:false,resume:None,discard:false,overwrite:false,recovery_id:new_id(),recoveries:vec![],path:String::new(),open_fit:None,open:false,dialog_action:ProjectAction::Open,dialog_path:String::new(),path_error:String::new(),pending_path:None,autosave:true,message:"Новый несохранённый проект".into(),request:None,history_open:false,undo:VecDeque::new(),redo:vec![],current:None,saved:None,last_recovery:None,check_at:0.,autosave_at:0.,dirty:false,confirm:None,recovery_worker:None,snapshot_worker:None,replay_worker:None,history_gate:HistoryGate::default()}}}
fn default_path()->PathBuf{std::env::var_os("HOME").or_else(||std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(||PathBuf::from(".")).join("Documents").join("UrbanThat").join("Без названия.urbanthat")}
fn recovery_path()->PathBuf{default_path().with_file_name("Recovery.urbanthat")}
fn atomic_save(path:&Path,bytes:&[u8])->Result<(),String>{write_file(path,bytes,true)}
fn write_file(path:&Path,bytes:&[u8],replace:bool)->Result<(),String>{
    let parent=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e|e.to_string())?;
    let temp=parent.join(format!(".urbanthat-{}.tmp",new_id()));
    let result=(||{let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(&temp)?;f.write_all(bytes)?;f.sync_all()?;drop(f);
        if replace { std::fs::rename(&temp,path)?; }
        else { std::fs::hard_link(&temp,path)?; let _=std::fs::remove_file(&temp); }
        Ok::<(),std::io::Error>(())})();
    if result.is_err(){let _=std::fs::remove_file(&temp);}result.map_err(|e|e.to_string())
}
impl ProjectSession{
    pub fn show_file_dialog(&mut self,action:ProjectAction){
        self.dialog_action=action;
        self.dialog_path=if self.path.is_empty(){default_path().to_string_lossy().into_owned()}else{self.path.clone()};
        self.path_error.clear();
        self.open=true;
    }
    fn path_kind(&self)->crate::file_dialog::PathKind{
        if self.dialog_action==ProjectAction::Save{crate::file_dialog::PathKind::ProjectSave}else{crate::file_dialog::PathKind::ProjectOpen}
    }
    fn apply_picker_choice(&mut self,choice:Option<PathBuf>){
        match self.path_kind().apply_choice(&mut self.dialog_path,choice){
            Ok(true)=>self.path_error.clear(),Ok(false)=>(),Err(error)=>self.path_error=error.into(),
        }
    }
    fn apply_clipboard_path(&mut self,text:Option<&str>,files:Vec<PathBuf>){
        match self.path_kind().apply_desktop_paste(&mut self.dialog_path,text,files){
            Ok(())=>self.path_error.clear(),Err(error)=>self.path_error=error.into(),
        }
    }
    // The explicit app button is the only point that stages the real file action.
    fn accept_dialog_path(&mut self)->bool{
        let Some(path)=crate::file_dialog::single_path(&self.dialog_path).map(PathBuf::from)else{
            self.path_error="Укажите один путь к файлу проекта.".into();return false;
        };
        match self.path_kind().apply_choice(&mut self.dialog_path,Some(path)){
            Ok(true)=>{
                self.path_error.clear();
                self.pending_path=Some(self.dialog_path.clone());
                self.request=Some(self.dialog_action);
                true
            },
            Ok(false)=>false,
            Err(error)=>{self.path_error=error.into();false},
        }
    }
    fn save_then_continue(&mut self){
        if let Some(action)=self.confirm.take(){
            self.resume=Some((action,self.pending_path.take()));
            self.request=Some(ProjectAction::Save);
        }
    }
    fn cancel(&mut self){
        self.resume=None;self.confirm=None;self.pending_path=None;
        self.discard=false;self.overwrite=false;self.path_error.clear();self.open=false;
    }
    pub(crate) fn workspace_id(&self) -> u64 { self.recovery_id }
    /// A one-shot presentation hint on opening a large ordinary model.
    pub(crate) fn take_open_fit(&mut self)->Option<(Vec2,f32)>{self.open_fit.take()}

    fn rotate_recovery(&mut self){
        self.recovery_id=new_id();self.last_recovery=None;
        self.recovery_worker=None;self.autosave_at=0.;
    }
    pub(crate) fn model_event(&mut self){self.history_gate.hint();}
    pub(crate) fn capture_activity(&mut self,active:bool){if self.history_gate.capture_active&&!active{self.history_gate.hint();}self.history_gate.capture_active=active;}
    pub(crate) fn replay_busy(&self)->bool{self.replay_worker.is_some()}
    pub fn can_undo(&self)->bool{!self.undo.is_empty()||self.snapshot_worker.is_some()}
    fn prepare_snapshot(&mut self,mut data:ProjectData){
        let old=self.current.clone();let saved=self.saved.clone();let (tx,rx)=std::sync::mpsc::sync_channel(1);self.history_gate.begin();
        std::thread::spawn(move||{let started=std::time::Instant::now();data.planning.retain_phases(&data.streets);let result=serde_json::to_vec(&data).map(|bytes|{let change=old.as_ref().filter(|old|old.as_ref()!=&bytes).map(|old|history::Change::new(old,&bytes));let dirty=saved.as_deref()!=Some(&bytes);SnapshotResult{bytes,change,dirty}}).map_err(|e|e.to_string());crate::performance::snapshot_worker(started);let _=tx.send(result);});self.snapshot_worker=Some(SnapshotWorker{rx:std::sync::Mutex::new(rx)});
    }
    fn accept_snapshot(&mut self,result:SnapshotResult){if self.current.is_none(){let pending=self.history_gate.pending;self.reset_history(result.bytes,true);self.history_gate.pending=pending;return}if let Some(change)=result.change{self.record_prepared(change);self.current=Some(HistoryBytes::new(result.bytes));self.dirty=result.dirty;}}
    fn poll_snapshot(&mut self)->Result<(),String>{let received=self.snapshot_worker.as_ref().and_then(|job|match job.rx.lock().ok()?.try_recv(){Ok(r)=>Some(r),Err(std::sync::mpsc::TryRecvError::Disconnected)=>Some(Err("Снимок истории прерван".into())),Err(std::sync::mpsc::TryRecvError::Empty)=>None});if let Some(v)=received{self.snapshot_worker=None;self.accept_snapshot(v?);}Ok(())}
    pub fn can_redo(&self)->bool{!self.redo.is_empty()}
    fn observe(&mut self,bytes:Vec<u8>){
        if self.current.as_deref()==Some(&bytes){return}
        if let Some(old)=self.current.take(){self.record(&old,&bytes);}
        self.current=Some(HistoryBytes::new(bytes));
        self.dirty=self.saved.as_ref()!=self.current.as_ref();
    }
    fn reset_history(&mut self,bytes:Vec<u8>,saved:bool){self.undo.clear();self.redo.clear();let bytes=HistoryBytes::new(bytes);self.current=Some(bytes.clone());self.saved=saved.then_some(bytes);self.dirty=!saved;self.history_gate.pending=false;}
}
// Opening urban districts at the generic 370m site camera is misleading.
// Keep existing camera behavior for small projects and never persist this fit.
/// Offline diagnostic: never writes the supplied document. Tests editor storage and
/// actual CPU model rebuild; no display/GPU, network or private paths in output.
pub(crate) fn check_native_project(path:&Path)->Result<serde_json::Value,String>{
    let t=std::time::Instant::now();let(data,_)=storage::load(path)?;let load_ms=t.elapsed().as_millis();
    let(mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    data.apply(&mut streets,&mut plan,&mut env,&mut import);
    let mut app=App::new();app.add_plugins(bevy::core::TaskPoolPlugin::default()).insert_resource(streets).insert_resource(plan).insert_resource(env).insert_resource(import)
        .init_resource::<Atlas>().init_resource::<VisualLibrary>().init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<Image>>().init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update,(rebuild_streets,rebuild_planning).chain());
    app.world_mut().resource_mut::<Atlas>().scale=Scale::District;
    let t=std::time::Instant::now();app.update();let rebuild_ms=t.elapsed().as_millis();
    let capture=|app:&App|serde_json::to_vec(&ProjectData::capture(app.world().resource::<StreetEditor>(),app.world().resource::<Planning>(),app.world().resource::<Environment>(),app.world().resource::<ImportState>())).map_err(|e|e.to_string());
    let summary=app.world().resource::<Planning>().native_object_summary();
    let roads=app.world().resource::<StreetEditor>().streets.len();
    let before=capture(&app)?;
    let key=app.world().resource::<Planning>().native_test_pick(app.world().resource::<ImportState>()).ok_or("Независимое здание не выбрано лучом")?;
    let(id,height,source)=app.world_mut().resource_mut::<Planning>().native_test_edit(key)?;
    let legal=app.world_mut().resource_mut::<Planning>().legal_diagnostic_edit()?;
    let t=std::time::Instant::now();app.update();let edit_ms=t.elapsed().as_millis();
    let after=capture(&app)?;let mut session=ProjectSession::default();session.reset_history(before.clone(),true);session.observe(after.clone());
    let undo=session.undo.back().ok_or("Правка не записана в историю")?;let undone=undo.apply(&after,false)?;let redone=undo.apply(&undone,true)?;
    if undone!=before||redone!=after{return Err("Undo/redo не восстановил модель".into())}
    let folder=std::env::temp_dir().join(format!("UrbanThat-native-check-{}",new_id()));std::fs::create_dir(&folder).map_err(|e|e.to_string())?;let temp=folder.join("proof.urbanthat");
    let recovered=(||{storage::save(&temp,&redone,false)?;storage::load(&temp).map(|(data,_)|data)})();let _=std::fs::remove_file(&temp);let _=std::fs::remove_dir(&folder);let recovered=recovered?;
    let(mut s,mut p,mut e,mut i)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());recovered.apply(&mut s,&mut p,&mut e,&mut i);
    if !p.native_test_state(id,height,&source){return Err("Повторное открытие не сохранило правку и источник".into())}
    if let Some(e)=&legal{if !p.legal_diagnostic_state(e){return Err("Повторное открытие не сохранило зону, источник или видимость слоя".into())}}
    Ok(serde_json::json!({"model":summary,"streets":roads,"load_ms":load_ms,"rebuild_ms":rebuild_ms,"edit_rebuild_ms":edit_ms,"picked_architecture":true,"edit_roundtrip":true,"storage_save_reopen":true,"undo_redo":true,"source_preserved":true,"legal_diagnostic":legal.map(|e|serde_json::json!({"checks":e.report,"visibility_and_geometry_reopened":true,"undo_redo":true}))}))
}
/// Same scenario adapter as the native Simulation workspace; no writes to the model.
pub(crate) fn load_traffic_capture(path:&Path,streets:&mut StreetEditor,plan:&mut Planning,env:&mut Environment,import:&mut ImportState)->Result<(),String>{
    let(data,_)=storage::load(path)?;data.apply(streets,plan,env,import);Ok(())
}
pub(crate) fn capture_traffic_frames(path:&Path,out:&Path)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let (mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    load_traffic_capture(path,&mut streets,&mut plan,&mut env,&mut import)?;
    let mut result=crate::simulation::traffic_frames(&plan,&streets,out)?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Source changed".into())}
    result["source_unchanged"]=serde_json::json!(true);Ok(result)
}
fn phase_diagnostic(mut streets:StreetEditor,mut plan:Planning,env:Environment,import:ImportState)->Result<serde_json::Value,String>{
    let timer=std::time::Instant::now();let original_book=plan.phases.clone();
    let before=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;
    let ids=plan.phase_demo(&streets)?;
    let (edits,groups)=plan.coordinate_table_diagnostic()?;
    let after=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;
    let expected_book=plan.phases.clone();let cards=plan.phase_objects(&streets);let kinds=cards.iter().map(|o|o.kind.as_str()).collect::<std::collections::BTreeSet<_>>();
    let mut session=ProjectSession::default();session.reset_history(before.clone(),true);session.observe(after.clone());
    let undo=session.undo.back().ok_or("История не записала этапы")?;let undone=undo.apply(&after,false)?;let redone=undo.apply(&undone,true)?;
    if undone!=before||redone!=after{return Err("Undo/redo этапов не восстановил документ".into())}
    let d=ProjectData::decode(&undone)?;let(mut s,mut p,mut e,mut i)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());d.apply(&mut s,&mut p,&mut e,&mut i);
    if p.phases!=original_book{return Err("Undo не восстановил исходную книгу этапов".into())}
    let dir=std::env::temp_dir().join(format!("UrbanThat-phase-{}",new_id()));std::fs::create_dir(&dir).map_err(|e|e.to_string())?;
    let path=dir.join("private-phase-proof.urbanthat");let disk=(||{storage::save(&path,&redone,false)?;storage::load(&path).map(|x|x.0)})();let _=std::fs::remove_dir_all(&dir);let reopened=disk?;
    reopened.apply(&mut streets,&mut plan,&mut e,&mut i);
    if plan.phases!=expected_book||!plan.coordinate_table_diagnostic_state(&edits){return Err("Сохранение этапов, координатных объектов или источников не восстановлено".into())}
    // Real physical deletion of an allowed thematic object must clear its phase and dangling dependency.
    let old=plan.districts.len();plan.districts.retain(|f|f.id!=ids[1]);if plan.districts.len()+1!=old{return Err("QA объект не удалён".into())}
    let deleted=ProjectData::capture(&streets,&plan,&e,&i);
    let raw=serde_json::to_vec(&deleted).map_err(|e|e.to_string())?;let checked=ProjectData::decode(&raw)?;
    checked.apply(&mut s,&mut p,&mut e,&mut i);
    if p.phases.assignments.contains_key(&ids[1])||p.phases.assignments.values().any(|b|[&b.base,&b.a,&b.b].into_iter().flatten().any(|x|x.depends_on.contains(&ids[1]))){return Err("Удалённый объект сохранил висящее назначение".into())}
    Ok(serde_json::json!({"phase_schema":1,"stages":expected_book.stages.len(),"assignments":expected_book.assignments.len(),"object_cards":cards.len(),"object_kinds":kinds,"scenario_inheritance":true,"date_state":true,"source_geometry_preserved_in_history":true,"undo_redo":true,"save_reopen":true,"delete_prunes":true,"coordinate_table_fragments":edits.len(),"coordinate_table_groups":groups,"coordinate_table_hidden_default":true,"coordinate_table_edit_save_source":true,"elapsed_ms":timer.elapsed().as_millis()}))
}
pub(crate) fn check_phases_fixture()->Result<serde_json::Value,String>{
    let (mut streets,mut plan)=(StreetEditor::default(),Planning::default());crate::simulation::seed_smoke(&mut plan,&mut streets);
    plan.districts.push(planning::districts::Feature::new(planning::districts::Kind::Forest,vec![Vec2::new(500.,100.),Vec2::new(750.,100.),Vec2::new(750.,450.),Vec2::new(500.,450.)],"QA лес".into()));
    phase_diagnostic(streets,plan,Environment::default(),ImportState::default())
}
pub(crate) fn check_phases_project(path:&Path)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let (mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    load_traffic_capture(path,&mut streets,&mut plan,&mut env,&mut import)?;
    let mut output=phase_diagnostic(streets,plan,env,import)?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Source changed".into())}
    output["source_unchanged"]=serde_json::json!(true);Ok(output)
}
pub(crate) fn capture_planning_frames(path:&Path,out:&Path)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let (mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    load_traffic_capture(path,&mut streets,&mut plan,&mut env,&mut import)?;
    // Exclusive new directory; never overwrite any supplied project or screenshot.
    std::fs::create_dir(out).map_err(|e|e.to_string())?;
    crate::simulation::economy_frame(&plan,&streets)?.save(out.join("economy.png")).map_err(|e|e.to_string())?;
    plan.phase_demo(&streets)?;
    crate::phases::offscreen(|ctx|{
        egui::TopBottomPanel::top("phase_offscreen_qa").show(ctx,|ui|{ui.strong("OFFSCREEN · реальная исходная геометрия / условные тестовые этапы (НЕ записаны в модель)");});
        plan.phase_workspace(ctx,&streets);
    }).save(out.join("phases.png")).map_err(|e|e.to_string())?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Source changed".into())}
    Ok(serde_json::json!({"source_unchanged":true,"mode":"offscreen_native_egui","phase_demo_only":true,"frames":2}))
}
pub(crate) fn check_governance_project(path:&Path,with_traffic:bool)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let(mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    load_traffic_capture(path,&mut streets,&mut plan,&mut env,&mut import)?;
    let mut out=crate::simulation::governance_check(plan.residents_input(&streets),plan.phases.clone(),with_traffic)?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Source changed".into())}out["source_unchanged"]=serde_json::json!(true);Ok(out)
}
pub(crate) fn capture_governance_frame(path:&Path,out:&Path)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let(mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    load_traffic_capture(path,&mut streets,&mut plan,&mut env,&mut import)?;
    let img=crate::simulation::governance_frame(&plan,&streets)?;
    let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(out).map_err(|e|e.to_string())?;
    image::DynamicImage::ImageRgb8(img).write_to(&mut f,image::ImageFormat::Png).map_err(|e|e.to_string())?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Source changed".into())}
    Ok(serde_json::json!({"source_unchanged":true,"mode":"offscreen_native_egui","traffic_evaluated":false}))
}
pub(crate) fn check_economy_project(path:&Path)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let (mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    load_traffic_capture(path,&mut streets,&mut plan,&mut env,&mut import)?;
    let mut result=crate::simulation::economy_check(plan.simulation_input(&streets))?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Исходный файл изменился".into())}
    result["source_unchanged"]=serde_json::json!(true);Ok(result)
}
pub(crate) fn check_traffic_project(path:&Path)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let (data,_)=storage::load(path)?;
    let (mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    data.apply(&mut streets,&mut plan,&mut env,&mut import);
    let mut result=crate::simulation::traffic_check(plan.residents_input(&streets))?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Исходный файл изменился".into())}
    result["source_unchanged"]=serde_json::json!(true);Ok(result)
}
pub(crate) fn check_residents_project(path:&Path)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let (data,_)=storage::load(path)?;
    let (mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    data.apply(&mut streets,&mut plan,&mut env,&mut import);
    let mut result=crate::simulation::residents_check(plan.residents_input(&streets))?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Исходный файл изменился".into())}
    result["source_unchanged"]=serde_json::json!(true);Ok(result)
}
pub(crate) fn check_simulation_project(path:&Path,candidate_largest:bool)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);let (data,_)=storage::load(path)?;let (mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());data.apply(&mut streets,&mut plan,&mut env,&mut import);let result=crate::simulation::check(plan.simulation_input(&streets),candidate_largest)?;if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Исходный файл изменился".into())}Ok(result)
}
fn big_boundary_fit(points:&[Vec2])->Option<(Vec2,f32)>{
    if points.len()<3||!points.iter().all(|p|p.is_finite()){return None}
    let mut lo=Vec2::splat(f32::INFINITY);let mut hi=Vec2::splat(f32::NEG_INFINITY);
    for p in points{lo=lo.min(*p);hi=hi.max(*p);}
    let extent=(hi-lo).max_element();
    if extent<5_000.||!extent.is_finite(){return None}
    Some(((lo+hi)*0.5,(extent*1.4/0.83).clamp(370.,600_000.)))
}
const ATLAS_OPEN_HINT:&str="Пакет .utproject — папка автономного атласа. Откройте: Территориальное планирование → ГИС → Автономный атлас → Открыть пакет.";
fn open_path(input:&str)->&str{
    let input=input.trim();
    input.strip_prefix('"').and_then(|v|v.strip_suffix('"')).or_else(||input.strip_prefix('\'').and_then(|v|v.strip_suffix('\''))).unwrap_or(input)
}
fn atlas_path(path:&Path)->bool{
    path.extension().and_then(|v|v.to_str()).is_some_and(|v|v.eq_ignore_ascii_case("utproject"))||path.is_dir()&&path.join("manifest.json").is_file()
}
pub fn project_ui(ctx:&egui::Context,p:&mut ProjectSession,clipboard:&mut bevy_egui::EguiClipboard,keys:&ButtonInput<KeyCode>,parent:Option<&winit::window::Window>){
    if !p.open{if p.history_open{p.history_ui(ctx);}return}
    let mut open=p.open;let mut close=false;
    let title=if p.overwrite{"Заменить существующий файл?"}else if p.confirm.is_some(){"Несохранённые изменения"}else if p.dialog_action==ProjectAction::Save{"Сохранить проект как"}else{"Открыть проект"};
    egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).default_width(510.).anchor(egui::Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{
        if p.overwrite {
            ui.label(&p.dialog_path);
            if ui.button("Заменить с резервной копией").clicked(){
                p.pending_path=Some(p.dialog_path.clone());p.request=Some(ProjectAction::Save);close=true;
            }
            if ui.button("Отмена").clicked(){p.cancel();close=true;}
        }else if let Some(action)=p.confirm{
            ui.label("Есть несохранённые изменения.");
            ui.small("Сохраните их или подтвердите сброс.");
            ui.horizontal(|ui|{
                if ui.button("Сохранить текущий").clicked(){p.save_then_continue();close=true;}
                if ui.button("Не сохранять и продолжить").clicked(){p.confirm=None;p.discard=true;p.request=Some(action);close=true;}
                if ui.button("Отмена").clicked(){p.cancel();close=true;}
            });
        }else{
            if p.dialog_action==ProjectAction::Recover{
                ui.label("Автокопии · новые сверху");
                egui::ScrollArea::vertical().max_height(180.).show(ui,|ui|{
                    for path in &p.recoveries{
                        if ui.button(path.file_name().unwrap().to_string_lossy().as_ref()).clicked(){
                            p.dialog_path=path.to_string_lossy().into_owned();p.path_error.clear();
                        }
                    }
                });
            }
            ui.label("Файл проекта (.urbanthat)");
            let previous=p.dialog_path.clone();
            let field=ui.add(egui::TextEdit::singleline(&mut p.dialog_path).desired_width(470.));
            if field.changed(){p.path_error.clear();}
            let pasted=if field.has_focus(){ui.input(|i|i.events.iter().find_map(|e|match e{egui::Event::Paste(text)=>Some(text.clone()),_=>None}))}else{None};
            let (choose,paste)=ui.horizontal_wrapped(|ui|(
                ui.button("Выбрать файл…").on_hover_text("Системный диалог, только выбор пути").clicked(),
                ui.button("Вставить").on_hover_text("Заменить путь из буфера обмена").clicked(),
            )).inner;
            if choose{
                let choice=p.path_kind().pick(&p.dialog_path,|dialog|if let Some(window)=parent{dialog.set_parent(window)}else{dialog});
                p.apply_picker_choice(choice);
            }else if paste||pasted.is_some()||(field.has_focus()&&crate::osm::paste_shortcut(keys)){
                let text=pasted.or_else(||crate::osm::clipboard_text(clipboard));
                // egui may already have inserted a clipboard event at the caret.
                // Restore the old whole candidate before validating replacement.
                if !paste{p.dialog_path=previous;}
                p.apply_clipboard_path(text.as_deref(),crate::file_dialog::clipboard_files());
            }
            if !p.path_error.is_empty(){ui.colored_label(ui.visuals().warn_fg_color,&p.path_error);}
            let is_atlas=p.dialog_action==ProjectAction::Open&&atlas_path(Path::new(open_path(&p.dialog_path)));
            if p.dialog_action==ProjectAction::Open{ui.small("Открывает сохранённый файл .urbanthat. Для папки .utproject используйте ГИС.");}
            if is_atlas{ui.colored_label(ui.visuals().warn_fg_color,ATLAS_OPEN_HINT);}else{ui.small(&p.message);}
            ui.horizontal(|ui|{
                if ui.add_enabled(!is_atlas&&p.path_error.is_empty()&&crate::file_dialog::single_path(&p.dialog_path).is_some(),egui::Button::new(if p.dialog_action==ProjectAction::Save{"Сохранить"}else{"Открыть"})).clicked(){
                    close=p.accept_dialog_path();
                }
                if ui.button("Отмена").clicked(){p.cancel();close=true;}
            });
        }
    });if !open{p.cancel();}else{p.open=!close;}
}
#[derive(Default)]
pub(crate) struct SnapshotCache {
    previous: Option<(TerrainProject, Vec<u8>)>,
}

impl SnapshotCache {
    // Comparing the grid directly avoids formatting every elevation on each
    // mouse release. The canonical bytes are the baseline for reversible edits.
    fn changed(&mut self, mut data: ProjectData) -> serde_json::Result<Option<Vec<u8>>> {
        if !data.terrain.has_grid() {
            self.previous = None;
            return serde_json::to_vec(&data).map(Some);
        }
        let terrain = std::mem::take(&mut data.terrain);
        let model = serde_json::to_vec(&data)?;
        if self.previous.as_ref().is_some_and(|(old, bytes)| bytes == &model && old == &terrain) {
            return Ok(None);
        }
        data.terrain = terrain;
        let full = serde_json::to_vec(&data)?;
        self.previous = Some((data.terrain, model));
        Ok(Some(full))
    }
}

pub fn project_tick(mut closing:EventReader<bevy::window::WindowCloseRequested>,mut exit:EventWriter<AppExit>,atlas:Res<Atlas>,mut session:ResMut<ProjectSession>,mut streets:ResMut<StreetEditor>,mut plan:ResMut<Planning>,mut env:ResMut<Environment>,mut import:ResMut<ImportState>,keys:Res<ButtonInput<KeyCode>>,mouse:Res<ButtonInput<MouseButton>>,time:Res<Time>){
    if closing.read().count()>0 && !session.open {
        if session.note_dirty{session.message="Сохраните изменения заметки перед закрытием".into();}
        else{session.request=Some(ProjectAction::Close);}
    }
    let now=time.elapsed_secs();let recovery_result=session.recovery_worker.as_ref().and_then(|job|{match job.rx.lock().ok()?.try_recv(){Ok(r)=>Some(r),Err(std::sync::mpsc::TryRecvError::Disconnected)=>Some(Err("Запись копии прервана".into())),Err(std::sync::mpsc::TryRecvError::Empty)=>None}});if let Some(result)=recovery_result{if let Some(job)=session.recovery_worker.take(){match result{Ok(())=>session.last_recovery=Some(job.bytes),Err(e)=>session.message=format!("Ошибка автосохранения — {e}")}}}
    if session.replay_busy(){
        match session.poll_replay(){
            Ok(Some(result))=>{
                let editing=plan.district_ui.open;let phase_open=plan.phase_ui.open;let brief=plan.brief_open;
                match result.data{
                    ReplayData::Metadata(data)=>plan.restore_metadata(data,&streets),
                    ReplayData::Full(data)=>{data.apply(&mut streets,&mut plan,&mut env,&mut import);plan.district_ui.open=editing;if phase_open{plan.phase_launch(&streets);}plan.brief_open=brief;import.cancel_pending();}
                }
                session.history_gate.stamp=Some(HistoryStamp::capture(&streets,&plan,&env,&import));
                session.history_gate.pending=false;
                session.message=if result.forward{"Повторить".into()}else{"Отменить".into()};
            }
            Ok(None)=>{},
            Err(e)=>session.message=format!("Ошибка истории — {e}"),
        }
        return
    }
    if !session.open&&session.request.is_none()&&!streets.keyboard_blocked&&!import.map_open{
        let cmd=keys.pressed(KeyCode::SuperLeft)||keys.pressed(KeyCode::SuperRight)||keys.pressed(KeyCode::ControlLeft)||keys.pressed(KeyCode::ControlRight);
        if (atlas.desk!=Desk::Simulation||plan.phase_ui.open)&&cmd&&keys.just_pressed(KeyCode::KeyZ){session.request=Some(if keys.pressed(KeyCode::ShiftLeft)||keys.pressed(KeyCode::ShiftRight){ProjectAction::Redo}else{ProjectAction::Undo});}
        if cmd&&keys.just_pressed(KeyCode::KeyS){if keys.pressed(KeyCode::ShiftLeft)||keys.pressed(KeyCode::ShiftRight){session.show_file_dialog(ProjectAction::Save);}else{session.request=Some(ProjectAction::Save);}}
        if cmd&&keys.just_pressed(KeyCode::KeyN){session.request=Some(ProjectAction::New);}
        if cmd&&keys.just_pressed(KeyCode::KeyO){session.show_file_dialog(ProjectAction::Open);}if !plan.phase_ui.open && !matches!(atlas.desk,Desk::Analytics|Desk::Simulation) && !atlas.access.open && plan.kind_matches(atlas.desk) && cmd&&keys.just_pressed(KeyCode::KeyD){plan.duplicate_selected(&mut streets);}if !plan.phase_ui.open&&cmd&&keys.just_pressed(KeyCode::KeyC){plan.copy_selection(&streets);}if !plan.phase_ui.open && !matches!(atlas.desk,Desk::Analytics|Desk::Simulation) && !atlas.access.open && cmd&&keys.just_pressed(KeyCode::KeyV){plan.paste_selection(&mut streets);}
    }
    // A file/Undo command always flushes the latest live model before acting; the UI remains responsive while the worker finishes.
    let stamp=HistoryStamp::capture(&streets,&plan,&env,&import);session.history_gate.revision(stamp);
    if keys.get_just_pressed().next().is_some()||mouse.just_released(MouseButton::Left)&&streets.ui_blocked{session.history_gate.hint();}
    let request=session.request;session.history_gate.flush(request);
    if let Err(e)=session.poll_snapshot(){session.message=format!("Ошибка снимка — {e}");session.request=None;session.history_gate.flush(None);session.history_gate.hint();session.dirty=true;return}
    let dragging=streets.ui_dragging||mouse.pressed(MouseButton::Left);
    if session.history_gate.ready(session.current.is_none(),session.snapshot_worker.is_some(),dragging,now,session.check_at){
        let started=std::time::Instant::now();plan.wiki_prune(&streets);let prune=started.elapsed();let capture=std::time::Instant::now();let data=ProjectData::capture_unretained(&streets,&plan,&env,&import);
        let data_time=capture.elapsed();let dispatch=std::time::Instant::now();session.check_at=now+0.20;session.prepare_snapshot(data);crate::performance::snapshot_breakdown(prune,data_time,dispatch.elapsed());crate::performance::snapshot_capture(started);
    }
    if session.snapshot_worker.is_some()||session.request.is_some()&&session.history_gate.pending{return}
    if let Some(action)=session.request.take(){
        session.history_gate.flush(None);
        if action==ProjectAction::Recover && session.pending_path.is_none(){
            session.recoveries=storage::recoveries();
            session.show_file_dialog(action);
            session.dialog_path=session.recoveries.first().map(|p|p.to_string_lossy().into_owned()).unwrap_or_default();session.path_error.clear();
            return;
        }
        let discard=std::mem::take(&mut session.discard);
        if matches!(action,ProjectAction::Close|ProjectAction::New|ProjectAction::Open|ProjectAction::Recover)&&session.dirty&&!discard{session.confirm=Some(action);session.open=true;return}
        match action{
            ProjectAction::Close=>{exit.send(AppExit::Success);return;}
            ProjectAction::Save=>{
                let Some(bytes)=session.current.clone() else{return};
                let requested=session.pending_path.take().unwrap_or_else(||session.path.clone());
                if requested.trim().is_empty(){session.show_file_dialog(ProjectAction::Save);return}
                let path=PathBuf::from(requested.trim());
                let replace=std::mem::take(&mut session.overwrite)||path==Path::new(&session.path);
                if !replace&&path.exists(){
                    session.dialog_path=requested;session.overwrite=true;session.open=true;return;
                }
                match storage::save(&path,&bytes,replace){
                    Ok(())=>{
                        session.path=path.to_string_lossy().into_owned();
                        session.saved=Some(bytes);session.dirty=false;
                        session.message=format!("Сохранено {}",path.display());
                        if let Some((next,target))=session.resume.take(){
                            session.pending_path=target;session.request=Some(next);
                        }
                    }
                    Err(e)=>{
                        session.message=format!("Ошибка сохранения — {e}");
                        session.show_file_dialog(ProjectAction::Save);session.dialog_path=requested;
                    }
                }
            }
            ProjectAction::Open|ProjectAction::Recover=>{
                let path=PathBuf::from(session.pending_path.take().unwrap_or_default().trim());
                let loaded=storage::load(&path);
                match loaded{Ok((data,bytes))=>{data.apply(&mut streets,&mut plan,&mut env,&mut import);import.cancel_pending();session.open_fit=if action==ProjectAction::Open{big_boundary_fit(&plan.boundary)}else{None};session.rotate_recovery();session.reset_history(bytes,action==ProjectAction::Open);if action==ProjectAction::Open{session.path=path.to_string_lossy().into_owned();}else{session.path.clear();}session.message=format!("Открыто {}",path.display());},Err(e)=>{session.message=format!("Ошибка открытия — {e}");session.dialog_action=action;session.open=true;}}
            },
            ProjectAction::New=>{let quality=streets.quality;*streets=StreetEditor::default();streets.quality=quality;plan.clear();*env=Environment::default();import.albums=default();import.views=default();import.link=default();import.origin=None;import.terrain=TerrainProject::default();import.terrain_revision=import.terrain_revision.wrapping_add(1);import.cancel_pending();if let Ok(bytes)=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)){session.reset_history(bytes,true);}session.pending_path=None;session.open_fit=None;session.path.clear();session.rotate_recovery();session.message="Новый проект".into();},
            ProjectAction::Undo|ProjectAction::Redo=>{
                match session.start_replay(action==ProjectAction::Redo){
                    Ok(true)=>session.message="Подготовка истории…".into(),
                    Ok(false)=>{},
                    Err(e)=>session.message=format!("Ошибка истории — {e}"),
                }
            }
        }
    }
    if session.autosave&&!session.history_gate.pending&&now>=session.autosave_at&&session.recovery_worker.is_none(){session.autosave_at=now+30.;if session.dirty&&session.current!=session.last_recovery{if let Some(bytes)=session.current.clone(){let (tx,rx)=std::sync::mpsc::channel();let data=bytes.clone();let id=session.recovery_id;let name=session.path.clone();std::thread::spawn(move||{let _=tx.send(storage::recover(id,&name,&data));});session.recovery_worker=Some(RecoveryWorker{bytes,rx:std::sync::Mutex::new(rx)});}}}
}
#[cfg(test)]mod tests{use super::*;
#[test]
fn cached_snapshot_detects_terrain_and_model_edits() {
    let mut import=ImportState::default();
    import.terrain=TerrainProject::demo();
    let mut streets=StreetEditor::default();
    let plan=Planning::default();
    let env=Environment::default();
    let mut cache=SnapshotCache::default();
    let snapshot=|s:&StreetEditor,i:&ImportState| ProjectData::capture(s,&plan,&env,i);
    let initial=cache.changed(snapshot(&streets,&import)).unwrap().unwrap();
    assert!(ProjectData::decode(&initial).unwrap().terrain.has_grid());
    assert!(cache.changed(snapshot(&streets,&import)).unwrap().is_none());
    streets.hour+=1.;
    assert!(cache.changed(snapshot(&streets,&import)).unwrap().is_some());
    import.terrain=TerrainProject::default();
    assert!(cache.changed(snapshot(&streets,&import)).unwrap().is_some());
    import.terrain=TerrainProject::demo();
    assert!(cache.changed(snapshot(&streets,&import)).unwrap().is_some());
}
#[test]fn atlas_is_not_a_native_project_file(){
    assert!(atlas_path(Path::new(open_path(r#""C:\Maps\Nikolaevsky.utproject""#))));
    assert!(atlas_path(Path::new(open_path(" '/tmp/Atlas.UTPROJECT' "))));
    assert!(!atlas_path(Path::new(open_path("project.urbanthat"))));
    assert!(storage::load(Path::new("missing.utproject")).err().unwrap().contains("Автономный атлас"));
}
#[test]
fn native_project_picker_only_stages_the_path_and_cancel_keeps_document() {
    let (streets,plan,env,import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    let bytes=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).unwrap();
    let mut session=ProjectSession::default();
    session.path="current.urbanthat".into();
    session.reset_history(bytes.clone(),true);
    let id=session.workspace_id();
    session.show_file_dialog(ProjectAction::Open);
    let before=session.dialog_path.clone();
    session.apply_picker_choice(None);
    assert_eq!(session.dialog_path,before);
    assert!(session.open);
    assert!(session.request.is_none()&&session.pending_path.is_none());
    session.apply_picker_choice(Some(PathBuf::from(r"C:\Проекты\Мой новый проект.urbanthat")));
    assert_eq!(session.dialog_path,r"C:\Проекты\Мой новый проект.urbanthat");
    assert_eq!(session.path,"current.urbanthat");
    assert_eq!(session.workspace_id(),id);
    assert!(!session.dirty&&!session.can_undo()&&!session.can_redo());
    assert_eq!(session.current.as_deref(),Some(&bytes));
    assert!(session.request.is_none()&&session.pending_path.is_none());
    assert!(session.accept_dialog_path()); // only the explicit app button queues Open
    assert!(session.request==Some(ProjectAction::Open));
    assert_eq!(session.pending_path.as_deref(),Some(r"C:\Проекты\Мой новый проект.urbanthat"));
    // Simulate cancellation before project_tick performs I/O.
    session.request=None;session.pending_path=None;
    session.apply_clipboard_path(Some("wrong.utproject"),vec![]);
    assert!(!session.path_error.is_empty());
    assert_eq!(session.dialog_path,r"C:\Проекты\Мой новый проект.urbanthat");
    session.apply_picker_choice(None);
    assert!(!session.path_error.is_empty()); // cancel changes neither path nor error
    session.cancel();
    assert!(!session.open&&session.request.is_none()&&session.pending_path.is_none());
    assert_eq!(session.path,"current.urbanthat");
    assert_eq!(session.current.as_deref(),Some(&bytes));
}
#[test]
fn save_picker_defers_write_and_preserves_project_history() {
    let mut session=ProjectSession::default();
    session.path="current.urbanthat".into();
    session.reset_history(vec![1],true);
    session.observe(vec![2]);
    session.show_file_dialog(ProjectAction::Save);
    let target=std::env::temp_dir().join(format!("Новый проект-{}",new_id()));
    let file=target.with_extension("urbanthat");
    assert!(!file.exists());
    session.apply_picker_choice(Some(target));
    assert_eq!(Path::new(&session.dialog_path),file);
    assert!(!file.exists());
    assert!(session.dirty&&session.can_undo()&&!session.can_redo());
    assert!(session.request.is_none()&&session.pending_path.is_none());
    assert_eq!(session.path,"current.urbanthat");
    session.apply_picker_choice(None);
    assert_eq!(Path::new(&session.dialog_path),file);
    assert!(session.accept_dialog_path());
    assert!(session.request==Some(ProjectAction::Save));
    assert_eq!(session.pending_path.as_deref().map(Path::new),Some(file.as_path()));
    assert!(!file.exists()); // the normal project_tick performs save/overwrite, not chooser
    session.request=None;session.cancel();
    assert!(!file.exists()&&session.dirty&&session.can_undo());
    assert_eq!(session.current.as_deref().map(Vec::as_slice),Some(&[2][..]));
}
#[test]fn stable_id(){assert_ne!(new_id(),new_id());}
#[test]fn mcp_batch_is_one_history_change(){
    use crate::planning::modeling::Composer;
    let mut streets=StreetEditor::default();let mut plan=Planning::default();
    let env=Environment::default();let import=ImportState::default();
    plan.dirty=false;streets.dirty=false;
    let mut c=Composer::default();
    let before=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).unwrap();
    c.stage_mcp(r#"{"ops":[{"kind":"park","size":[40,60]},{"kind":"water","size":[20,30],"offset":[100,0]}]}"#,&plan,&streets,Vec2::ZERO,true,None).unwrap();
    assert_eq!(before,serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).unwrap());
    c.apply_preview(&mut plan,&mut streets,None,true).unwrap();
    let after=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).unwrap();
    let mut session=ProjectSession::default();session.reset_history(before.clone(),true);session.observe(after.clone());
    assert_eq!(session.undo.len(),1);assert_eq!(session.undo.back().unwrap().apply(&after,false).unwrap(),before);
}
#[test]fn history_roundtrip(){let mut s=ProjectSession::default();s.reset_history(vec![1],true);s.observe(vec![2]);assert_eq!(s.undo.back().unwrap().apply(&[2],false).unwrap(),vec![1]);assert!(s.dirty);}
#[test]fn project_roundtrip(){let s=StreetEditor::default();let p=Planning::default();let e=Environment::default();let i=ImportState::default();let b=serde_json::to_vec(&ProjectData::capture(&s,&p,&e,&i)).unwrap();assert!(ProjectData::decode(&b).is_ok());}

#[test]
fn legacy_project_and_custom_section_roundtrip() {
    let mut streets = StreetEditor::default();
    let planning = Planning::default();
    let environment = Environment::default();
    let import = ImportState::default();
    let mut legacy = serde_json::to_value(ProjectData::capture(&streets,&planning,&environment,&import)).unwrap();
    legacy["version"]=1.into();
    legacy.as_object_mut().unwrap().remove("junction_edits");
    let profile = legacy["default_profile"].as_object_mut().unwrap();
    for field in ["section", "road_class", "direction", "speed_limit_kph"] {
        profile.remove(field);
    }
    let old = ProjectData::decode(&serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert_eq!(old.default_profile, Profile::default());

    let mut section = CrossSection::from_legacy(&old.default_profile);
    section.left.push(Band::new(BandKind::Cycle, 2.0));
    section.left.swap(0, 1);
    streets.default_profile.section = Some(section);
    streets.default_profile.direction = Direction::Forward;
    streets.default_profile.speed_limit_kph = Some(30);
    let bytes = serde_json::to_vec(&ProjectData::capture(&streets,&planning,&environment,&import)).unwrap();
    let restored = ProjectData::decode(&bytes).unwrap();
    assert_eq!(restored.default_profile, streets.default_profile);
    assert_eq!(restored.default_profile.bounds(), [-7.25, 5.25]);
}

#[test]
fn junction_settings_roundtrip_through_project_history() {
    let mut streets = StreetEditor::default();
    let mut planning = Planning::default();
    let mut environment = Environment::default();
    let mut import = ImportState::default();
    let a = ApproachKey { street:new_id(),reversed:false };
    let b = ApproachKey { street:new_id(),reversed:false };
    let c = ApproachKey { street:a.street,reversed:true };
    let mut edit = JunctionEdit {
        id:new_id(),anchor:Vec2::new(25.0,12.0),approaches:vec![a,c,b],
        no_crosswalk:[b].into(),corners:vec![],prohibited:Default::default(),refuges:Default::default(),turn_lanes:Default::default(),
    };
    edit.set_radius(a,b,Some(12.0));
    let before = serde_json::to_vec(&ProjectData::capture(&streets,&planning,&environment,&import)).unwrap();
    let mut session = ProjectSession::default();
    session.reset_history(before,true);
    streets.junction_edits.push(edit.clone());
    let after=serde_json::to_vec(&ProjectData::capture(&streets,&planning,&environment,&import)).unwrap();
    session.observe(after);
    let restored=ProjectData::decode(session.current.as_ref().unwrap()).unwrap();
    assert_eq!(restored.junction_edits,std::slice::from_ref(&edit));
    session.replay(false).unwrap().unwrap()
        .apply(&mut streets,&mut planning,&mut environment,&mut import);
    assert!(streets.junction_edits.is_empty());
}
}

#[test]
fn territory_project_and_legacy_file() {
    let mut import = ImportState::default();
    let mut streets = StreetEditor::default();
    let mut plan = Planning::default();
    let mut env = Environment::default();
    let mut file = serde_json::to_value(ProjectData::capture(&streets,&plan,&env,&import)).unwrap();
    file.as_object_mut().unwrap().remove("link");
    file.as_object_mut().unwrap().remove("views");
    file.as_object_mut().unwrap().remove("albums");
    assert!(ProjectData::decode(&serde_json::to_vec(&file).unwrap()).is_ok());
    file["link"] = serde_json::json!({"path":"region.utproject","styles":[],"views":[
        {"name":"Центр","target":[110.,80.],"distance":42000.,"styles":[]}
    ]});
    ProjectData::decode(&serde_json::to_vec(&file).unwrap()).unwrap()
        .apply(&mut streets,&mut plan,&mut env,&mut import);
    let restored = serde_json::to_value(ProjectData::capture(&streets,&plan,&env,&import)).unwrap();
    assert_eq!(restored["link"],file["link"]);
}

#[cfg(test)]
mod session_tests {
    use super::*;

    fn harness() -> App {
        let mut app = App::new();
        app.add_event::<bevy::window::WindowCloseRequested>()
            .init_resource::<Time>()
            .init_resource::<Atlas>()
            .init_resource::<ProjectSession>()
            .init_resource::<StreetEditor>()
            .init_resource::<Planning>()
            .init_resource::<Environment>()
            .init_resource::<ImportState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, project_tick);
        app.world_mut().resource_mut::<ProjectSession>().autosave = false;
        settle(&mut app);
        app
    }

    // Production operations are asynchronous; drive the actual project_tick until the command
    // and bounded worker complete, then assert the same user-visible state as before.
    fn settle(app:&mut App){
        for _ in 0..5000{app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(16));app.update();let s=app.world().resource::<ProjectSession>();if s.snapshot_worker.is_none()&&!s.replay_busy()&&s.request.is_none()&&!s.history_gate.pending{return}std::thread::sleep(std::time::Duration::from_millis(1));}
        panic!("Project command did not settle");
    }

    fn edit(app: &mut App, action: ProjectAction) {
        app.world_mut().resource_mut::<StreetEditor>().hour = 4.25;
        app.world_mut().resource_mut::<ProjectSession>().request = Some(action);
        settle(app);
    }

    #[test]
    fn asynchronous_metadata_undo_preserves_live_geometry_and_revision(){
        let mut app=harness();
        let revision={let mut p=app.world_mut().resource_mut::<Planning>();p.dirty=false;p.district_revision};
        let original_terrain=app.world().resource::<ImportState>().terrain_revision;
        {let mut p=app.world_mut().resource_mut::<Planning>();p.wiki=Some(Default::default());}
        {let mut session=app.world_mut().resource_mut::<ProjectSession>();session.model_event();}
        settle(&mut app);
        {let mut session=app.world_mut().resource_mut::<ProjectSession>();session.request=Some(ProjectAction::Undo);}
        settle(&mut app);
        let p=app.world().resource::<Planning>();
        assert!(p.wiki.is_none()&&!p.dirty);assert_eq!(p.district_revision,revision);
        assert_eq!(app.world().resource::<ImportState>().terrain_revision,original_terrain);
        {let mut session=app.world_mut().resource_mut::<ProjectSession>();session.request=Some(ProjectAction::Redo);}
        settle(&mut app);
        let p=app.world().resource::<Planning>();assert!(p.wiki.is_some()&&!p.dirty);assert_eq!(p.district_revision,revision);
    }
    #[test]
    fn large_native_project_open_fits_only_once(){
        let mut app=harness();
        let mut plan=Planning::default();
        plan.boundary=vec![Vec2::new(1_000.,2_000.),Vec2::new(12_000.,2_000.),Vec2::new(12_000.,8_000.),Vec2::new(1_000.,8_000.)];
        let path=std::env::temp_dir().join(format!("large-fit-{}.urbanthat",new_id()));
        let bytes=serde_json::to_vec(&ProjectData::capture(&StreetEditor::default(),&plan,&Environment::default(),&ImportState::default())).unwrap();
        storage::save(&path,&bytes,false).unwrap();
        {let mut session=app.world_mut().resource_mut::<ProjectSession>();session.pending_path=Some(path.to_string_lossy().into_owned());session.request=Some(ProjectAction::Open);}
        settle(&mut app);
        {let mut session=app.world_mut().resource_mut::<ProjectSession>();let (center,distance)=session.take_open_fit().unwrap();assert_eq!(center,Vec2::new(6_500.,5_000.));assert!(distance>11_000.);assert_eq!(session.take_open_fit(),None);assert!(!session.dirty&&!session.can_undo());}
        assert!(big_boundary_fit(&[Vec2::ZERO,Vec2::X,Vec2::Y]).is_none());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn failed_open_after_discard_keeps_unsaved_state() {
        let mut app = harness();
        let missing = std::env::temp_dir().join(format!("missing-{}.urbanthat", new_id()));
        app.world_mut().resource_mut::<ProjectSession>().pending_path =
            Some(missing.to_string_lossy().into_owned());
        edit(&mut app, ProjectAction::Open);
        let mut session = app.world_mut().resource_mut::<ProjectSession>();
        assert!(session.confirm == Some(ProjectAction::Open));
        let before = session.current.clone();
        let saved = session.saved.clone();
        session.request = session.confirm.take();
        session.open = false;
        session.discard = true;
        settle(&mut app);
        let session = app.world().resource::<ProjectSession>();
        assert!(session.dirty && session.open && session.message.starts_with("Ошибка открытия"));
        assert_eq!(session.current, before);
        assert_eq!(session.saved, saved);
        assert_eq!(app.world().resource::<StreetEditor>().hour, 4.25);
    }

    #[test]
    fn first_save_prompts_then_resumes_new() {
        let mut app = harness();
        edit(&mut app, ProjectAction::Save);
        let mut session = app.world_mut().resource_mut::<ProjectSession>();
        assert!(session.open && session.path.is_empty() && session.dirty);
        session.cancel();
        session.request = Some(ProjectAction::New);
        settle(&mut app);
        let mut session = app.world_mut().resource_mut::<ProjectSession>();
        assert!(session.confirm == Some(ProjectAction::New));
        session.save_then_continue();
        session.open = false;
        settle(&mut app);
        let path = std::env::temp_dir().join(format!("test-{}.urbanthat", new_id()));
        let mut session = app.world_mut().resource_mut::<ProjectSession>();
        assert!(session.open && session.dialog_action == ProjectAction::Save);
        session.pending_path = Some(path.to_string_lossy().into_owned());
        session.open = false;
        session.request = Some(ProjectAction::Save);
        settle(&mut app);
        assert_eq!(storage::load(&path).unwrap().0.hour, 4.25);
        settle(&mut app);
        let session = app.world().resource::<ProjectSession>();
        assert!(session.path.is_empty() && !session.dirty && !session.can_undo());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn closing_dirty_window_waits_for_decision() {
        let mut app = harness();
        let window = app.world_mut().spawn_empty().id();
        app.world_mut().resource_mut::<StreetEditor>().hour = 4.25;
        app.world_mut().send_event(bevy::window::WindowCloseRequested { window });
        settle(&mut app);
        let session = app.world().resource::<ProjectSession>();
        assert!(session.confirm == Some(ProjectAction::Close) && session.open);
        assert!(app.world().resource::<Events<AppExit>>().is_empty());
    }
}

#[test]
fn precision_array_is_one_reversible_edit(){
    let mut plan=Planning::default();
    let mut streets=StreetEditor::default();
    let mut env=Environment::default();
    let mut import=ImportState::default();
    let id=plan.precision_fixture(&mut streets);
    let bytes=|p:&Planning,s:&StreetEditor,e:&Environment,i:&ImportState|
        serde_json::to_vec(&ProjectData::capture(s,p,e,i)).unwrap();
    let before=bytes(&plan,&streets,&env,&import);
    let mut session=ProjectSession::default();
    session.reset_history(before.clone(),true);
    plan.precision_fixture_edit(&mut streets,id);
    let after=bytes(&plan,&streets,&env,&import);
    let json:serde_json::Value=serde_json::from_slice(&after).unwrap();
    assert_eq!(json["planning"]["layers"]["member"].as_object().unwrap().len(),4);
    session.observe(after.clone());
    session.replay(false).unwrap().unwrap().apply(&mut streets,&mut plan,&mut env,&mut import);
    assert_eq!(bytes(&plan,&streets,&env,&import),before);
    assert!(!session.can_undo());
    session.replay(true).unwrap().unwrap().apply(&mut streets,&mut plan,&mut env,&mut import);
    assert_eq!(bytes(&plan,&streets,&env,&import),after);
}

#[test]
fn native_project_diagnostic_initializes_terrain_task_pool(){
    let mut streets=StreetEditor::default();streets.quality=0;
    let mut plan=Planning::default();let source=ObjectSource{provider:"Test terrain fixture".into(),reference:"Synthetic source".into(),..default()};
    plan.import_native_building(vec![Vec2::ZERO,Vec2::X*20.,Vec2::splat(20.),Vec2::Y*20.],3.2,Some(source)).unwrap();
    let mut import=ImportState::default();import.terrain=TerrainProject::demo();
    let bytes=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&Environment::default(),&import)).unwrap();
    let dir=std::env::temp_dir().join(format!("UrbanThat-native-test-{}",new_id()));std::fs::create_dir(&dir).unwrap();let path=dir.join("source.urbanthat");storage::save(&path,&bytes,false).unwrap();
    let result=check_native_project(&path);assert_eq!(std::fs::read(&path).unwrap(),bytes);std::fs::remove_file(&path).unwrap();std::fs::remove_dir(&dir).unwrap();
    let result=result.unwrap();assert_eq!(result["model"]["native_architecture"],1);assert_eq!(result["source_preserved"],true);assert_eq!(result["storage_save_reopen"],true);assert_eq!(result["undo_redo"],true);
}

#[test]
fn simulation_view_native_document_is_main83_compatible(){
    // Main #83's exact persistent Desk variants. This intentionally cannot deserialize Simulation.
    #[derive(serde::Deserialize,Debug,PartialEq,Eq)] enum Main83Desk{Site,Streets,Zones,Architecture,Map,Analytics,Territory}
    #[derive(serde::Deserialize)] struct OldView{desk:Main83Desk}
    let mut plan=Planning::default();let streets=StreetEditor::default();let env=Environment::default();let mut import=ImportState::default();
    plan.import_native_building(vec![Vec2::ZERO,Vec2::new(10.,0.),Vec2::splat(10.),Vec2::new(0.,10.)],3.2,Some(ObjectSource{provider:"QA synthetic building".into(),reference:"fixture for compatibility test".into(),..default()})).unwrap();
    import.views=crate::views::simulation_legacy_fixture();let bytes=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).unwrap();
    let raw:serde_json::Value=serde_json::from_slice(&bytes).unwrap();let legacy:OldView=serde_json::from_value(raw["views"]["entries"][0].clone()).unwrap();assert_eq!(legacy.desk,Main83Desk::Map);assert!(!String::from_utf8_lossy(&bytes).contains("\"Simulation\""));
    let path=std::env::temp_dir().join(format!("UrbanThat-sim-compat-{}.urbanthat",new_id()));storage::save(&path,&bytes,false).unwrap();let(data,_)=storage::load(&path).unwrap();std::fs::remove_file(&path).unwrap();let reopened=serde_json::to_value(data).unwrap();assert_eq!(reopened["views"]["entries"][0]["desk"],"Map");
    // Optional source-only fixture for exact historical executable smoke; absent in normal CI.
    if let Some(path)=std::env::var_os("UT_SIM_COMPAT_FIXTURE"){storage::save(Path::new(&path),&bytes,false).unwrap();}
}

#[test]
fn phase_project_native_history_and_persistence(){assert!(check_phases_fixture().unwrap()["undo_redo"]==true);}

pub(crate) fn check_calibration_project(path:&Path,traffic:bool)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let(mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    load_traffic_capture(path,&mut streets,&mut plan,&mut env,&mut import)?;
    let mut out=crate::simulation::calibration_check(plan.residents_input(&streets),traffic)?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Source changed".into())}out["source_unchanged"]=serde_json::json!(true);Ok(out)
}
pub(crate) fn capture_calibration_frame(path:&Path,out:&Path)->Result<serde_json::Value,String>{
    let before=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?);
    let(mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());load_traffic_capture(path,&mut streets,&mut plan,&mut env,&mut import)?;
    let img=crate::simulation::calibration_frame(&plan,&streets)?;
    let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(out).map_err(|e|e.to_string())?;
    image::DynamicImage::ImageRgb8(img).write_to(&mut f,image::ImageFormat::Png).map_err(|e|e.to_string())?;
    if before!=md5::compute(std::fs::read(path).map_err(|e|e.to_string())?){return Err("Source changed".into())}
    Ok(serde_json::json!({"source_unchanged":true,"mode":"offscreen_native_egui","traffic_evaluated":false}))
}


pub(crate) fn seed_simulation_fixture(plan:&mut Planning,streets:&mut StreetEditor)->Result<(),String>{
    let data=ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune.urbanthat"))?;
    let(mut env,mut import)=(Environment::default(),ImportState::default());data.apply(streets,plan,&mut env,&mut import);Ok(())
}

/// Exercises real native project capture, history, recalculation, storage and loader.
/// User source is read-only; edits are applied only to an independent in-memory copy.
pub(crate) fn check_simulation_input_persistence(path:Option<&Path>)->Result<serde_json::Value,String>{
    let source_sha=path.map(|p|std::fs::read(p).map(|b|md5::compute(b))).transpose().map_err(|e|e.to_string())?;
    let d=if let Some(p)=path{storage::load(p)?.0}else{ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune.urbanthat"))?};
    let(mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());d.apply(&mut streets,&mut plan,&mut env,&mut import);
    let version=if plan.wiki.is_some(){4}else{3};
    let orig=plan.simulation_inputs.clone().ok_or("Нет входных данных проекта")?;
    let before=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;
    let initial=crate::simulation::check(plan.simulation_input(&streets),false)?;
    let m=plan.simulation_inputs.as_mut().ok_or("Нет входных данных")?;let o=m.origins.first_mut().ok_or("Нет населения")?;o.residents=o.residents.checked_add(1).ok_or("overflow")?;if let Some(x)=&mut o.alternative_residents{*x=x.checked_add(1).ok_or("overflow")?;}if let Some(b)=&mut m.economy_basis{b.population=b.population.checked_add(1).ok_or("overflow")?;}
    let edited=m.clone();m.validate_storage()?;
    let changed=crate::simulation::check(plan.simulation_input(&streets),false)?;
    if changed["population"].as_u64()!=initial["population"].as_u64().map(|n|n+1)||changed["baseline_fingerprint"]==initial["baseline_fingerprint"]{return Err("Изменение населения не повлияло на расчёт".into())}
    let after=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;
    let(mut a,mut b):(serde_json::Value,serde_json::Value)=(serde_json::from_slice(&before).map_err(|e|e.to_string())?,serde_json::from_slice(&after).map_err(|e|e.to_string())?);
    a["planning"].as_object_mut().unwrap().remove("simulation");b["planning"].as_object_mut().unwrap().remove("simulation");if a!=b{return Err("Обновление входов затронуло геометрию или этапы".into())}
    let mut session=ProjectSession::default();session.reset_history(before.clone(),true);session.observe(after.clone());let change=session.undo.back().ok_or("История не записала входы")?;let undone=change.apply(&after,false)?;let redone=change.apply(&undone,true)?;
    if undone!=before||redone!=after{return Err("Undo/Redo входных данных".into())}
    ProjectData::decode(&undone)?.apply(&mut streets,&mut plan,&mut env,&mut import);if plan.simulation_inputs!=Some(orig){return Err("Undo не восстановил данные".into())}
    let folder=std::env::temp_dir().join(format!("urbanthat-inputs-{}",new_id()));std::fs::create_dir(&folder).map_err(|e|e.to_string())?;let p=folder.join("edited.urbanthat");let reopen=(||{storage::save(&p,&redone,false)?;storage::load(&p)})();let _=std::fs::remove_dir_all(folder);let(d,_)=reopen?;
    if d.version!=version{return Err("Сохранённый проект с данными имеет неверную версию".into())}d.apply(&mut streets,&mut plan,&mut env,&mut import);if plan.simulation_inputs!=Some(edited){return Err("Открытие не восстановило данные".into())}
    let legacy=ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune-legacy.urbanthat"))?;legacy.apply(&mut streets,&mut plan,&mut env,&mut import);if plan.simulation_inputs.is_some()||crate::simulation::check(plan.simulation_input(&streets),false).is_ok(){return Err("Legacy проект получил неявные входные данные".into())}
    let dangling=ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune-dangling.urbanthat"))?;dangling.apply(&mut streets,&mut plan,&mut env,&mut import);let dangling_error=crate::simulation::check(plan.simulation_input(&streets),false).err().ok_or("Висящая ссылка не остановила расчёт")?;
    if let Some(p)=path{if Some(md5::compute(std::fs::read(p).map_err(|e|e.to_string())?))!=source_sha{return Err("Исходный проект изменён".into())}}
    Ok(serde_json::json!({"simulation_input_persistence":true,"undo_redo":true,"save_reopen":true,"version":version,"legacy_v2_missing_guard":true,"dangling_reference_guard":dangling_error,"geometry_and_phases_unchanged":true,"population_before":initial["population"],"population_after":changed["population"],"baseline_before":initial["baseline_fingerprint"],"baseline_after":changed["baseline_fingerprint"],"source_unchanged":true}))
}
#[test]fn simulation_project_inputs_native_recompute_and_history(){assert!(check_simulation_input_persistence(None).is_ok());}

/// Exact project decode, native selection, Wiki CRUD & history and real disk roundtrip.
/// All temporary modifications are confined to an independent snapshot.
pub(crate) fn seed_wiki_fixture(plan:&mut Planning,streets:&mut StreetEditor)->Result<(),String>{let data=ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune-wiki.urbanthat"))?;let(mut env,mut import)=(Environment::default(),ImportState::default());data.apply(streets,plan,&mut env,&mut import);Ok(())}
pub(crate) fn check_wiki_project(path:Option<&Path>)->Result<serde_json::Value,String>{
    use crate::wiki::{Note,Metric,Value,Status,Source};use crate::planning::districts::Kind;
    let source=path.map(|p|std::fs::read(p).map(md5::compute)).transpose().map_err(|e|e.to_string())?;
    let d=if let Some(path)=path{storage::load(path)?.0}else{ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune-wiki.urbanthat"))?};
    let (mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());d.apply(&mut streets,&mut plan,&mut env,&mut import);
    let original=plan.wiki.clone().ok_or("Нет Wiki для проверки")?;
    let original_summary=original.summary();let initial=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;
    let mut atlas=Atlas::default();let mut orbit=Orbit{yaw:0.65,pitch:0.85,distance:370.,target:Vec3::ZERO,top:true};
    let live=plan.snapshot().phase_ids(&streets.streets);let selected=plan.districts.iter().find(|x|x.kind==Kind::SettlementPoint).ok_or("Нет точки для выбора")?.id;
    if !plan.wiki_focus(selected,&mut streets,&mut orbit,&mut atlas)||plan.wiki_selected(&streets)!=Some(selected){return Err("Выбор нативного объекта не работает".into())}
    let src=Source{title:"QA conditional provenance".into(),reference:"fixture:temporary-edit".into(),date:"2032 synthetic test".into(),status:Status::Assumption,detail:"Temporary acceptance test only".into()};
    let mut panel=crate::wiki::Panel::default();let mut b=original.clone();let note=b.next_id();let metric=b.next_id();
    b.notes.push(Note{id:note,title:"QA Wiki temporary evidence".into(),body:"Test edit".into(),tags:vec!["qa-temporary".into()],object_ids:vec![selected],sources:vec![src.clone()],status:Status::Assumption,..default()});
    b.metrics.push(Metric{id:metric,title:"QA Wiki temporary metric".into(),value:Value::Number(17.),unit:"persons".into(),date:"2032 test".into(),object_ids:vec![selected],tags:vec!["qa-temporary".into()],sources:vec![src],status:Status::Assumption,..default()});
    if !panel.commit(&mut plan.wiki,b.clone(),&live){return Err("Не удалось добавить записи".into())}
    b.notes.iter_mut().find(|n|n.id==note).unwrap().body="QA changed evidence".into();b.metrics.iter_mut().find(|m|m.id==metric).unwrap().value=Value::Number(18.);
    if !panel.commit(&mut plan.wiki,b.clone(),&live)||b.search("qa-temporary","all",Some(selected),Some(Status::Assumption),0,50)["total"]!=2{return Err("Не найдена изменённая запись".into())}
    let after=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;
    let(mut a,mut x):(serde_json::Value,serde_json::Value)=(serde_json::from_slice(&initial).map_err(|e|e.to_string())?,serde_json::from_slice(&after).map_err(|e|e.to_string())?);a["planning"].as_object_mut().unwrap().remove("wiki");x["planning"].as_object_mut().unwrap().remove("wiki");if a!=x{return Err("Wiki изменила исходную геометрию / симуляцию / этапы".into())}
    let mut session=ProjectSession::default();session.reset_history(initial.clone(),true);session.observe(after.clone());let c=session.undo.back().ok_or("Wiki отсутствует в истории")?;let undone=c.apply(&after,false)?;let redone=c.apply(&undone,true)?;if undone!=initial||redone!=after{return Err("Wiki UndoRedo".into())}
    let folder=std::env::temp_dir().join(format!("urbanthat-wiki-{}",new_id()));std::fs::create_dir(&folder).map_err(|e|e.to_string())?;let target=folder.join("wiki.urbanthat");let reopened=(||{storage::save(&target,&redone,false)?;storage::load(&target)})();let _=std::fs::remove_dir_all(folder);let(d,_)=reopened?;if d.version!=4||d.planning.wiki!=Some(b.clone()){return Err("Wiki v4 переоткрытие".into())}
    // Native object authoring path for arbitrary project terrain; link can be removed with object, note remains.
    let fid=plan.create_wiki_diagnostic_forest()?;let live=plan.snapshot().phase_ids(&streets.streets);b.notes.iter_mut().find(|n|n.id==note).unwrap().object_ids.push(fid);if let Some(other_note)=b.notes.iter().find(|n|n.id!=note).map(|n|n.id){b.notes.iter_mut().find(|n|n.id==note).unwrap().related_notes.push(other_note);}if !panel.commit(&mut plan.wiki,b.clone(),&live){return Err("Не удалось привязать новый объект".into())}let with_native=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;if !plan.remove_district_id(fid){return Err("Не удалён нативный лес".into())}plan.wiki_prune(&streets);let mut cleared=plan.wiki.clone().unwrap();if cleared.notes.iter().any(|n|n.object_ids.contains(&fid))||!cleared.notes.iter().find(|n|n.id==note).is_some_and(|n|n.detached_object_ids.contains(&fid)){return Err("Висящая ссылка / утрата исторической области".into())}let without_native=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;let mut h=ProjectSession::default();h.reset_history(with_native.clone(),true);h.observe(without_native.clone());let change=h.undo.back().ok_or("Удаление объекта не в истории")?;let restored=change.apply(&without_native,false)?;if restored!=with_native||change.apply(&restored,true)?!=without_native{return Err("UndoRedo удаления/геопривязки".into())}let restored=ProjectData::decode(&restored)?;if !restored.planning.wiki.as_ref().unwrap().notes.iter().any(|n|n.object_ids.contains(&fid)){return Err("Undo не восстановил ссылку".into())}
    // Relations are removed with note, other evidence retained. No duplicate/unknown source link is accepted.
    let related=cleared.next_id();cleared.notes.push(Note{id:related,title:"QA relation".into(),related_notes:vec![note],..default()});cleared.remove(note);cleared.remove(metric);if cleared.notes.iter().any(|n|n.related_notes.contains(&note)){return Err("Висящая связь заметки".into())}cleared.validate(&plan.snapshot().phase_ids(&streets.streets))?;
    let mut invalid=b.clone();invalid.notes[0].object_ids.push(u64::MAX-1);if invalid.validate(&live).is_ok(){return Err("Недействительная ссылка принята".into())}let mut bad=b.clone();bad.notes[0].photos.push(crate::wiki::Photo{title:"QA forbidden URL".into(),url:"file:///etc/passwd".into()});if bad.validate(&live).is_ok(){return Err("Локальная ссылка принята в фото".into())}
    let mut legacy=serde_json::to_value(ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;legacy["version"]=serde_json::json!(3);if ProjectData::decode(&serde_json::to_vec(&legacy).unwrap()).is_ok(){return Err("v3 с Wiki принят".into())}
    let old=ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune.urbanthat"))?;if old.planning.wiki.is_some(){return Err("Старая модель получила постороннюю Wiki".into())}
    if let Some(path)=path{if Some(md5::compute(std::fs::read(path).map_err(|e|e.to_string())?))!=source{return Err("Исходник изменён".into())}}
    Ok(serde_json::json!({"wiki":original_summary,"native_selection":true,"native_forest_add":true,"note_metric_crud":true,"source_filter":true,"deleted_object_unlinked":true,"deleted_object_history_restored":true,"deleted_note_unlinked":true,"undo_redo":true,"save_reopen":true,"version":4,"v3_guard":true,"source_unchanged":true,"geometry_simulation_phases_unchanged":true,"invalid_reference_guard":true,"unsafe_photo_guard":true,"legacy_no_wiki":true}))
}
#[test]fn wiki_native_history_and_selection(){assert!(check_wiki_project(None).is_ok());}

#[test]fn idle_snapshot_gate_admits_only_real_hint_or_flush(){let mut g=HistoryGate::default();let s=HistoryStamp::capture(&StreetEditor::default(),&Planning::default(),&Environment::default(),&ImportState::default());g.revision(s.clone());assert!(g.ready(true,false,false,0.,0.));g.begin();for i in 0..1000{g.revision(s.clone());assert!(!g.ready(false,false,false,i as f32,0.));}g.hint();assert!(!g.ready(false,false,true,10.,0.));assert!(g.ready(false,false,false,10.,0.));g.begin();g.flush(Some(ProjectAction::Save));assert!(g.ready(false,false,true,10.,20.));g.begin();g.flush(Some(ProjectAction::Save));assert!(!g.ready(false,false,false,100.,0.));g.flush(None);}
#[test]fn asynchronous_snapshot_retains_undo_redo_and_source(){let s=StreetEditor::default();let p=Planning::default();let e=Environment::default();let i=ImportState::default();let mut data=ProjectData::capture(&s,&p,&e,&i);let mut session=ProjectSession::default();let initial=serde_json::to_vec(&data).unwrap();session.reset_history(initial.clone(),true);data.hour=4.;let changed=serde_json::to_vec(&data).unwrap();session.prepare_snapshot(data);while session.snapshot_worker.is_some(){session.poll_snapshot().unwrap();std::thread::sleep(std::time::Duration::from_millis(1));}assert_eq!(session.current.as_deref(),Some(&changed));assert!(session.can_undo());session.replay(false).unwrap().unwrap();assert_eq!(session.current.as_deref(),Some(&initial));session.replay(true).unwrap().unwrap();assert_eq!(session.current.as_deref(),Some(&changed));}

/// CPU benchmark uses the actual native project loader, planner, exact legacy and cached
/// district painters plus egui tessellation. No GPU timings, network or source writes.
pub(crate) fn benchmark_project(path:Option<&Path>,frames:usize,focus:Option<Vec2>,draw_only:bool,boundary_distance:f32)->Result<serde_json::Value,String>{
    use crate::performance::{counts,percentiles};use crate::planning::districts::{RenderCache,DrawStats};
    let frames=frames.clamp(3,120);let source=path.map(|p|std::fs::read(p).map(md5::compute)).transpose().map_err(|e|e.to_string())?;
    let t=std::time::Instant::now();let d=if let Some(p)=path{storage::load(p)?.0}else{ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune-wiki.urbanthat"))?};let load_ms=t.elapsed().as_secs_f64()*1000.;
    let(mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());d.apply(&mut streets,&mut plan,&mut env,&mut import);import.publishing=true;
    // Optional public synthetic legal polygons only in the explicit benchmark fixture, never inserted into arbitrary projects.
    if path.is_none(){use crate::planning::districts::{Feature,Kind};for j in 0..10{for i in 0..20{let lo=Vec2::new(i as f32*35.,j as f32*35.);let mut f=Feature::new(Kind::LegalZone,vec![lo,lo+Vec2::X*35.,lo+Vec2::splat(35.),lo+Vec2::Y*35.],format!("QA synthetic zone {j}"));let mut source=ObjectSource{provider:"QA synthetic source".into(),reference:"fixture:performance".into(),..default()};source.attributes.insert("document_type".into(),"GP".into());source.attributes.insert("source_group_id".into(),format!("row-{j}"));source.attributes.insert("confidence_tier".into(),"rough_draft".into());f.source=Some(source);plan.districts.push(f);plan.district_revision=new_id();}}}
    let mut app=App::new();app.add_plugins(bevy::core::TaskPoolPlugin::default()).insert_resource(streets).insert_resource(plan).insert_resource(env).insert_resource(import).init_resource::<Atlas>().init_resource::<VisualLibrary>().init_resource::<Assets<Mesh>>().init_resource::<Assets<Image>>().init_resource::<Assets<StandardMaterial>>().add_systems(Update,(rebuild_streets,rebuild_planning).chain());
    app.world_mut().resource_mut::<Atlas>().scale=Scale::Plan;app.world_mut().resource_mut::<Atlas>().desk=Desk::Territory;
    let t=std::time::Instant::now();app.update();let rebuild_ms=t.elapsed().as_secs_f64()*1000.;
    let count_summary=app.world().resource::<Planning>().native_object_summary();let roads=app.world().resource::<StreetEditor>().streets.len();let flags=app.world_mut().resource_mut::<Planning>().diagnostic_legal_layers([true,true,true,true,false]);
    let lohi=app.world().resource::<Planning>().boundary.iter().copied().fold(None,|acc:Option<(Vec2,Vec2)>,q|Some(acc.map_or((q,q),|(lo,hi)|(lo.min(q),hi.max(q))))).unwrap_or((Vec2::splat(-500.),Vec2::splat(500.)));
    let wide=(lohi.0+lohi.1)*0.5;let local=focus.or_else(||app.world().resource::<Planning>().districts.iter().find(|f|f.kind==crate::planning::districts::Kind::SettlementPoint).and_then(|f|f.points.first().copied())).unwrap_or(wide);
    let screen=egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1440.,900.));let clip=egui::Rect::from_min_max(egui::pos2(269.,33.),egui::pos2(1105.,868.));let ctx=egui::Context::default();crate::editor::configure_workspace_fonts(&ctx);
    fn draw_frame(ctx:&egui::Context,screen:egui::Rect,clip:egui::Rect,plan:&Planning,center:Vec2,distance:f32,legacy:bool,cache:&mut RenderCache)->(f64,DrawStats,usize,usize){let t=std::time::Instant::now();let px=screen.height()/(distance*0.83);let project=|p:Vec2|{let v=(p-center)*px;screen.center()+egui::vec2(v.x,v.y)};let lo=center+Vec2::new(clip.left()-screen.center().x,clip.top()-screen.center().y)/px;let hi=lo+Vec2::new(clip.width(),clip.height())/px;let mut stats=DrawStats::default();let out=ctx.run(egui::RawInput{screen_rect:Some(screen),..default()},|ctx|{let painter=ctx.layer_painter(egui::LayerId::background()).with_clip_rect(clip);if legacy{plan.draw_districts_legacy(&painter,project,px);}else{stats=plan.draw_districts_cached(&painter,project,px,lo,hi,cache);}});let meshes=ctx.tessellate(out.shapes,out.pixels_per_point);let verts=meshes.iter().map(|p|match &p.primitive{egui::epaint::Primitive::Mesh(m)=>m.vertices.len(),_=>0}).sum();(t.elapsed().as_secs_f64()*1000.,stats,meshes.len(),verts)}
    let mut cases=vec![];let wide_distance=((lohi.1-lohi.0).max_element()*1.7).clamp(1300.,600000.);let local_distance=3900.;let boundary_preview=crate::boundary_preview::benchmark(&app.world().resource::<Planning>().boundary,app.world().resource::<ImportState>(),local,wide,wide_distance,boundary_distance,frames);if boundary_preview["exact_sampled_geometry_equal"]!=true||boundary_preview["source_segments"]!=boundary_preview["cached_segments"]{return Err("Boundary display cache changed exact geometry".into())}
    for (name,center,distance,layers,motion) in [("wide_normal_idle",wide,wide_distance,[true,true,true,true,false],false),("wide_rough_compare",wide,wide_distance,[true,true,true,true,true],false),("local_gp_pan",local,local_distance,[true,false,true,true,true],true),("local_pzz_pan",local,local_distance,[false,true,true,true,true],true),("local_both_pan_zoom",local,local_distance,[true,true,true,true,true],true)]{
        app.world_mut().resource_mut::<Planning>().diagnostic_legal_layers(layers);let plan=app.world().resource::<Planning>();let mut cache=RenderCache::default();let pos=|i:usize|if motion{center+Vec2::new((i%19)as f32*8.-72.,(i%13)as f32*5.-30.)}else{center};let zoom=|i:usize|if motion{distance*(1.+((i%9)as f32-4.)*0.012)}else{distance};
        let old_first=draw_frame(&ctx,screen,clip,plan,center,distance,true,&mut cache).0;let (new_first,first_stats,_,_)=draw_frame(&ctx,screen,clip,plan,center,distance,false,&mut cache);
        let mut old=vec![];let mut new=vec![];let mut sums=[0usize;4];let mut maxverts=[0usize;2];let mut last=DrawStats::default();for i in 0..frames{let(a,_,_,v)=draw_frame(&ctx,screen,clip,plan,pos(i),zoom(i),true,&mut cache);let(b,stats,_,w)=draw_frame(&ctx,screen,clip,plan,pos(i),zoom(i),false,&mut cache);old.push(a);new.push(b);sums[0]+=stats.candidates;sums[1]+=stats.visible_features;sums[2]+=stats.triangulations;sums[3]+=stats.group_unions;maxverts[0]=maxverts[0].max(v);maxverts[1]=maxverts[1].max(w);last=stats;}
        cases.push(serde_json::json!({"name":name,"layers":layers,"legacy_cpu":percentiles(&old),"cached_cpu":percentiles(&new),"first_legacy_ms":old_first,"first_cached_ms":new_first,"first_stats":first_stats,"last_stats":last,"mean_candidates":sums[0] as f64/frames as f64,"mean_visible_features":sums[1] as f64/frames as f64,"warm_triangulations":sums[2],"warm_union_builds":sums[3],"max_tessellated_vertices_legacy_cached":maxverts}));
    }
    app.world_mut().resource_mut::<Planning>().diagnostic_legal_layers(flags);
    let union=if draw_only{let mut cache=RenderCache::default();cache.diagnostic_union_stats(app.world().resource::<Planning>(),None)}else{let mut cache=RenderCache::default();cache.diagnostic_union_stats(app.world().resource::<Planning>(),None)};
    // Full actual map painter (including roads, architecture, labels, source filters).
    let mut full_map=vec![];let mut full_map_pan=vec![];for i in 0..frames*2{let motion=i>=frames;let center=if motion{local+Vec2::new(((i%19)as f32-9.)*8.,0.)}else{wide};let distance=if motion{local_distance}else{wide_distance};let orbit=Orbit{yaw:0.65,pitch:0.85,distance,target:Vec3::new(center.x,0.,center.y),top:true};let t=std::time::Instant::now();let out=ctx.run(egui::RawInput{screen_rect:Some(screen),..default()},|ctx|{egui::SidePanel::left("benchmark_tools").exact_width(269.).show(ctx,|_|{});egui::SidePanel::right("benchmark_properties").exact_width(335.).show(ctx,|_|{});egui::TopBottomPanel::top("benchmark_top").exact_height(33.).show(ctx,|_|{});egui::TopBottomPanel::bottom("benchmark_bottom").exact_height(32.).show(ctx,|_|{});app.world_mut().resource_scope(|w,mut atlas:Mut<Atlas>|{atlas.paint(ctx,&orbit,w.resource::<Planning>(),w.resource::<StreetEditor>(),w.resource::<ImportState>(),&[])});});let _=ctx.tessellate(out.shapes,out.pixels_per_point);if motion{full_map_pan.push(t.elapsed().as_secs_f64()*1000.)}else{full_map.push(t.elapsed().as_secs_f64()*1000.)}}
    let wiki_cpu=if let Some(book)=app.world().resource::<Planning>().wiki.clone(){let p=app.world().resource::<Planning>();let objects=p.phase_objects(app.world().resource::<StreetEditor>());let sources=p.simulation_sources(app.world().resource::<StreetEditor>());let mut b=Some(book.clone());let mut panel=crate::wiki::Panel::default();panel.smoke(&book);let orbit=Orbit{yaw:0.65,pitch:0.85,distance:wide_distance,target:Vec3::new(wide.x,0.,wide.y),top:true};let mut samples=vec![];for _ in 0..frames{let t=std::time::Instant::now();let out=ctx.run(egui::RawInput{screen_rect:Some(screen),..default()},|ctx|{panel.show(ctx,&mut b,&objects,&sources,None);panel.draw_markers(ctx,b.as_ref().unwrap(),&objects,app.world().resource::<ImportState>(),&orbit,true,None);});let _=ctx.tessellate(out.shapes,out.pixels_per_point);samples.push(t.elapsed().as_secs_f64()*1000.);}if b!=Some(book){return Err("Wiki benchmark changed data".into())}percentiles(&samples)}else{serde_json::Value::Null};
    let mut history=serde_json::Value::Null;let mut scale=serde_json::Value::Null;let mut editing=serde_json::Value::Null;
    let capture=|app:&App|ProjectData::capture(app.world().resource::<StreetEditor>(),app.world().resource::<Planning>(),app.world().resource::<Environment>(),app.world().resource::<ImportState>());
    let bytes=|app:&App|serde_json::to_vec(&capture(app)).map_err(|e|e.to_string());
    if !draw_only{
        let original=bytes(&app)?;let mut old=SnapshotCache::default();let mut old_ms=vec![];for _ in 0..5{let t=std::time::Instant::now();let _=old.changed(capture(&app)).map_err(|e|e.to_string())?;old_ms.push(t.elapsed().as_secs_f64()*1000.);}
        let stamp=HistoryStamp::capture(app.world().resource::<StreetEditor>(),app.world().resource::<Planning>(),app.world().resource::<Environment>(),app.world().resource::<ImportState>());let mut gate=HistoryGate::default();gate.revision(stamp.clone());gate.begin();let mut gate_ms=vec![];let mut captures=0;for i in 0..120{let t=std::time::Instant::now();gate.revision(stamp.clone());if gate.ready(false,false,false,i as f32,0.){captures+=1;}gate_ms.push(t.elapsed().as_secs_f64()*1000.);}if captures!=0{return Err("Idle captured full snapshot".into())}history=serde_json::json!({"legacy_unchanged_full_snapshot":percentiles(&old_ms),"revision_gate_idle":percentiles(&gate_ms),"idle_full_captures":captures});
        let first=counts();let rev=app.world().resource::<Planning>().model_revision;let mut seq=vec![];for mode in [Scale::District,Scale::Plan,Scale::District,Scale::Plan]{let t=std::time::Instant::now();app.world_mut().resource_mut::<Atlas>().scale=mode;app.update();seq.push(serde_json::json!({"scale":format!("{mode:?}"),"cpu_update_ms":t.elapsed().as_secs_f64()*1000.,"model_revision_unchanged":app.world().resource::<Planning>().model_revision==rev}));}let last=counts();if last[0]!=first[0]||bytes(&app)?!=original{return Err("Camera scale changed native plan or rebuilt model".into())}scale=serde_json::json!({"sequence":seq,"model_rebuild_delta":last[0]-first[0],"visual_rebuild_delta":last[1]-first[1],"geometry_and_metrics_preserved":true,"gpu_measured":false});
        let t=std::time::Instant::now();let key=app.world().resource::<Planning>().native_test_pick(app.world().resource::<ImportState>());let select_ms=t.elapsed().as_secs_f64()*1000.;if let Some(key)=key{let t=std::time::Instant::now();let(id,height,src)=app.world_mut().resource_mut::<Planning>().native_test_edit(key)?;let edit_ms=t.elapsed().as_secs_f64()*1000.;let t=std::time::Instant::now();app.update();let calc_ms=t.elapsed().as_secs_f64()*1000.;let changed=bytes(&app)?;let mut session=ProjectSession::default();session.reset_history(original.clone(),true);let t=std::time::Instant::now();app.world_mut().resource_scope(|w,mut p:Mut<Planning>|p.wiki_prune(w.resource::<StreetEditor>()));let prune_ui_ms=t.elapsed().as_secs_f64()*1000.;let started_capture=std::time::Instant::now();let data=ProjectData::capture_unretained(app.world().resource::<StreetEditor>(),app.world().resource::<Planning>(),app.world().resource::<Environment>(),app.world().resource::<ImportState>());let capture_ui_ms=started_capture.elapsed().as_secs_f64()*1000.;let dispatch=std::time::Instant::now();session.prepare_snapshot(data);let snapshot_dispatch_ui_ms=dispatch.elapsed().as_secs_f64()*1000.;let clone_ms=t.elapsed().as_secs_f64()*1000.;while session.snapshot_worker.is_some(){session.poll_snapshot()?;std::thread::sleep(std::time::Duration::from_millis(1));}let ready_ms=t.elapsed().as_secs_f64()*1000.;if session.current.as_deref()!=Some(&changed){return Err("Async history lost edit".into())}let t=std::time::Instant::now();if !session.start_replay(false)?{return Err("No Undo".into())}let undo_dispatch_ms=t.elapsed().as_secs_f64()*1000.;let undo=loop{if let Some(result)=session.poll_replay()?{break match result.data{ReplayData::Full(data)=>*data,ReplayData::Metadata(_)=>return Err("Expected geometry history".into())}}std::thread::sleep(std::time::Duration::from_millis(1));};let undo_ms=t.elapsed().as_secs_f64()*1000.;if session.current.as_deref()!=Some(&original){return Err("Undo mismatch".into())}if !session.start_replay(true)?{return Err("No Redo".into())}let redo=loop{if let Some(result)=session.poll_replay()?{break match result.data{ReplayData::Full(data)=>*data,ReplayData::Metadata(_)=>return Err("Expected geometry history".into())}}std::thread::sleep(std::time::Duration::from_millis(1));};if session.current.as_deref()!=Some(&changed){return Err("Redo mismatch".into())}let(mut s,mut p,mut e,mut i)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());undo.apply(&mut s,&mut p,&mut e,&mut i);redo.apply(&mut s,&mut p,&mut e,&mut i);if !p.native_test_state(id,height,&src){return Err("Native edit/source not restored".into())}editing=serde_json::json!({"native_ray_pick_ms":select_ms,"edit_operation_ms":edit_ms,"native_recalculate_ms":calc_ms,"history_clone_ui_ms":clone_ms,"history_live_prune_ui_ms":prune_ui_ms,"history_capture_data_ui_ms":capture_ui_ms,"history_dispatch_ui_ms":snapshot_dispatch_ui_ms,"history_worker_ready_ms":ready_ms,"undo_decode_ms":undo_ms,"undo_request_ui_ms":undo_dispatch_ms,"undo_redo_source_preserved":true});}
    }
    if let Some(p)=path{if Some(md5::compute(std::fs::read(p).map_err(|e|e.to_string())?))!=source{return Err("Benchmark changed source".into())}}
    Ok(serde_json::json!({"schema":"urbanthat-u1p-cpu/1","source_md5_not_auth":source.map(|x|format!("{x:x}")),"source_unchanged":true,"profile":if cfg!(debug_assertions){"dev-unoptimized"}else{"optimized"},"resolution":[1440,900],"viewport":[269,33,1105,868],"frames_per_case":frames,"quality":app.world().resource::<StreetEditor>().quality,"metrics":count_summary,"roads":roads,"load_ms":load_ms,"initial_native_rebuild_ms":rebuild_ms,"scope":"Actual native loader, legacy/cached territorial renderer and egui CPU tessellation; full cached native map; headless 3D model/update only, no GPU or physical hardware FPS.","district_cases":cases,"group_union":union,"boundary_preview_cpu":boundary_preview,"full_native_map_idle":percentiles(&full_map),"full_native_map_first_frame_ms":full_map.first(),"full_native_map_prepare_frame_ms":full_map.get(1),"full_native_map_warm_idle":percentiles(&full_map[2..]),"full_native_map_pan":percentiles(&full_map_pan),"wiki_panel_cpu":wiki_cpu,"history":history,"scale_only":scale,"native_edit":editing,"counters":crate::performance::counters()}))
}

#[test]
fn shared_history_worker_retain_after_delete_is_canonical(){
    let input=ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune-wiki.urbanthat")).unwrap();
    let(mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    input.apply(&mut streets,&mut plan,&mut env,&mut import);
    let initial=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).unwrap();
    let mut session=ProjectSession::default();session.reset_history(initial.clone(),true);
    assert!(std::sync::Arc::ptr_eq(session.current.as_ref().unwrap(),session.saved.as_ref().unwrap()));
    // The fixture has Wiki-linked settlement 102 and phase-assigned forest 301.
    // Remove geometry without pre-pruning to exercise the worker's retention.
    assert!(plan.remove_district_id(102));assert!(plan.remove_district_id(301));
    let raw=ProjectData::capture_unretained(&streets,&plan,&env,&import);
    let canonical=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).unwrap();
    assert_ne!(serde_json::to_vec(&raw).unwrap(),canonical);
    let saved=session.saved.as_ref().unwrap().clone();
    session.prepare_snapshot(raw);
    assert!(std::sync::Arc::ptr_eq(&saved,session.current.as_ref().unwrap()));
    while session.snapshot_worker.is_some(){session.poll_snapshot().unwrap();std::thread::sleep(std::time::Duration::from_millis(1));}
    assert_eq!(session.current.as_deref(),Some(&canonical));assert!(session.dirty);
    assert_eq!(session.saved.as_deref(),Some(&initial));
    for (forward,expected) in [(false,&initial),(true,&canonical)]{
        assert!(session.start_replay(forward).unwrap());
        let replay=loop{if let Some(r)=session.poll_replay().unwrap(){break r}std::thread::sleep(std::time::Duration::from_millis(1));};
        assert!(matches!(replay.data,ReplayData::Full(_)));assert_eq!(session.current.as_deref(),Some(expected));
    }
    let path=std::env::temp_dir().join(format!("history-retention-{}.urbanthat",new_id()));
    storage::save(&path,session.current.as_ref().unwrap(),false).unwrap();
    let(_,saved_bytes)=storage::load(&path).unwrap();std::fs::remove_file(path).unwrap();
    assert_eq!(saved_bytes,canonical);
}

/// Actual local provider acceptance on arbitrary native project or independent
/// fixture. All external file writes are in an owned temporary QA directory;
/// the input project's original bytes are read only.
pub(crate) fn check_wiki_sync_project(path:Option<&Path>)->Result<serde_json::Value,String>{
    use crate::wiki_sync::{self as sync,Binding,Provider,Decision,ChangeKind,Availability};
    use std::sync::atomic::{AtomicBool,AtomicUsize};
    let original=path.map(|p|std::fs::read(p).map(md5::compute)).transpose().map_err(|e|e.to_string())?;
    let data=if let Some(p)=path{storage::load(p)?.0}else{ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune-wiki.urbanthat"))?};
    let(mut streets,mut plan,mut env,mut import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());data.apply(&mut streets,&mut plan,&mut env,&mut import);
    let before=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;
    let live=plan.snapshot().phase_ids(&streets.streets);
    let mut book=plan.wiki.clone().unwrap_or_default();
    let original_book=book.clone();
    let existing=book.notes.iter().find(|n|!n.object_ids.is_empty()&&!book.sync.as_ref().is_some_and(|s|s.records.iter().any(|r|r.note_id==Some(n.id)))).or_else(||book.notes.iter().find(|n|!book.sync.as_ref().is_some_and(|s|s.records.iter().any(|r|r.note_id==Some(n.id))))).cloned().ok_or("Для пилота нужна хотя бы одна существующая заметка")?;
    let folder=std::env::temp_dir().canonicalize().map_err(|e|e.to_string())?.join(format!("urban-wiki-sync-native-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&folder).map_err(|e|e.to_string())?;
    let result=(||->Result<serde_json::Value,String>{
        let a=folder.join("external-attach.md");let b=folder.join("new-external.txt");
        std::fs::write(&a,"# QA external document\nNot an observation.").map_err(|e|e.to_string())?;
        std::fs::write(&b,"QA new external text.").map_err(|e|e.to_string())?;
        let binding=Binding{id:uuid::Uuid::new_v4().to_string(),label:"QA external materials".into(),provider:Provider::Local{folder:Some(folder.to_string_lossy().into_owned()),files:vec![]}};
        let scan=||sync::local::scan(&binding,&AtomicBool::new(false),&AtomicUsize::new(0));
        let mut preview=sync::preview(&book,&binding,scan()?)?;
        let attach=preview.changes.iter().position(|c|c.name=="external-attach.md").ok_or("Локальный файл не найден")?;
        sync::choose_existing(&mut preview,attach,&book,Some(existing.id))?;
        let decisions=preview.changes.iter().enumerate().map(|(i,c)|if i==attach{Decision::KeepLocal}else{c.default_decision()}).collect::<Vec<_>>();
        book=sync::apply(&book,&preview,&decisions,&live)?;
        if book.notes.len()!=original_book.notes.len()+1||book.notes.iter().find(|n|n.id==existing.id)!=Some(&existing)||book.metrics!=original_book.metrics{
            return Err("Привязка изменила содержимое существующей Wiki".into())
        }
        let id=book.sync.as_ref().unwrap().records.iter().find(|r|r.external.name=="new-external.txt").and_then(|r|r.note_id).ok_or("Новая заметка отсутствует")?;
        {let note=book.notes.iter_mut().find(|n|n.id==id).unwrap();note.body.push_str("\nNative annotation.");note.tags.push("qa-local-note".into());if let Some(&object)=live.iter().next(){note.object_ids.push(object);}}
        let renamed=folder.join("renamed-external.txt");std::fs::rename(&b,&renamed).map_err(|e|e.to_string())?;
        std::fs::write(&renamed,"QA changed external text.").map_err(|e|e.to_string())?;
        let p=sync::preview(&book,&binding,scan()?)?;
        let conflict_index=p.changes.iter().position(|c|c.note_id==Some(id)&&c.kind==ChangeKind::Conflict).ok_or("Переименование и внешняя правка не сопоставлены")?;
        let decisions=p.changes.iter().enumerate().map(|(i,c)|if i==conflict_index {Decision::KeepLocal}else{c.default_decision()}).collect::<Vec<_>>();
        book=sync::apply(&book,&p,&decisions,&live)?;
        let n=book.notes.iter().find(|n|n.id==id).unwrap();if !n.body.ends_with("Native annotation.")||!n.tags.iter().any(|s|s=="qa-local-note"){return Err("Локальная аннотация потеряна".into())}
        std::fs::remove_file(&renamed).map_err(|e|e.to_string())?;
        let p=sync::preview(&book,&binding,scan()?)?;let decisions=p.changes.iter().map(|c|c.default_decision()).collect::<Vec<_>>();
        book=sync::apply(&book,&p,&decisions,&live)?;
        if book.sync.as_ref().unwrap().records.iter().find(|r|r.note_id==Some(id)).is_none_or(|r|r.availability!=Availability::Missing)||book.notes.iter().all(|n|n.id!=id){return Err("Отсутствующий документ удалил нативную заметку".into())}
        // An unchanged scan must not duplicate records or erase annotations.
        let p=sync::preview(&book,&binding,scan()?)?;let ds=p.changes.iter().map(|c|c.default_decision()).collect::<Vec<_>>();let again=sync::apply(&book,&p,&ds,&live)?;
        if again!=book{return Err("Повторный проход изменил уже синхронизированную Wiki".into())}
        let mut altered=serde_json::from_slice::<serde_json::Value>(&before).map_err(|e|e.to_string())?;
        let before_without=altered["planning"].as_object_mut().ok_or("Планировка отсутствует")?.remove("wiki");
        plan.wiki=Some(book);let after=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;
        let mut after_value=serde_json::from_slice::<serde_json::Value>(&after).map_err(|e|e.to_string())?;
        if after_value["version"]!=5{return Err("Неверная версия синхронизированного проекта".into())}
        after_value["version"]=altered["version"].clone();after_value["planning"].as_object_mut().unwrap().remove("wiki");
        if altered!=after_value{return Err("Синхронизация изменила геометрию/симуляцию/этапы".into())}
        let _=before_without;
        let mut session=ProjectSession::default();session.reset_history(before.clone(),true);session.observe(after.clone());
        let change=session.undo.back().ok_or("Нет транзакции Wiki")?;
        if change.apply(&after,false)?!=before||change.apply(&before,true)?!=after{return Err("История синхронизации не точна".into())}
        let v5=folder.join("qa-snapshot.urbanthat");storage::save(&v5,&after,false)?;
        let(reopened,reopened_bytes)=storage::load(&v5)?;if reopened_bytes!=after||reopened.version!=5{return Err("Ошибка повторного открытия v5".into())}
        let mut wrong=serde_json::from_slice::<serde_json::Value>(&after).map_err(|e|e.to_string())?;wrong["version"]=serde_json::json!(4);if ProjectData::decode(&serde_json::to_vec(&wrong).unwrap()).is_ok(){return Err("Нет защитного ограничения v5".into())}
        let external=plan.wiki.as_ref().unwrap().inspect(existing.id).ok_or("Нет связанной заметки")?;
        if external.get("external_source").is_none(){return Err("Нет метаданных внешнего источника".into())}
        let same=path.map(|p|std::fs::read(p).map(md5::compute)).transpose().map_err(|e|e.to_string())?==original;
        if !same{return Err("Исходный проект изменён".into())}
        Ok(serde_json::json!({"source_unchanged":same,"native_existing_note_attach":true,"native_links_tags_sources_preserved":true,"new_note_added":true,"rename_edit_conflict":true,"keep_local_annotation":true,"missing_preserved":true,"no_duplicate_replay":true,"geometry_simulation_phases_unchanged":true,"undo_redo":true,"v5_save_reopen":true,"old_reader_guard":true,"external_metadata":true,"local_provider":"actual filesystem; isolated synthetic external texts, no factual claims","google_live_verified":false,"google_auth_required":true,"source_notes":original_book.notes.len(),"result_notes":plan.wiki.as_ref().unwrap().notes.len()}))
    })();let _=std::fs::remove_dir_all(folder);result
}

/// Public software QA fixture; real native editing + persistence, no real geography.
pub(crate) fn visual_city_fixture(path:&Path)->Result<(),String>{
    let(mut streets,mut plan,env,import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    planning::amenity::seed_city(&mut plan,&mut streets)?;streets.quality=2;
    let bytes=serde_json::to_vec(&ProjectData::capture(&streets,&plan,&env,&import)).map_err(|e|e.to_string())?;
    ProjectData::decode(&bytes)?;storage::save(path,&bytes,false)
}
pub(crate) fn check_visual_city()->Result<serde_json::Value,String>{
    let(mut streets,mut plan,env,import)=(StreetEditor::default(),Planning::default(),Environment::default(),ImportState::default());
    planning::amenity::seed_city(&mut plan,&mut streets)?;streets.quality=2;
    let mut app=App::new();app.add_plugins(bevy::core::TaskPoolPlugin::default()).insert_resource(streets).insert_resource(plan).insert_resource(env).insert_resource(import)
        .init_resource::<Atlas>().init_resource::<VisualLibrary>().init_resource::<Assets<Mesh>>().init_resource::<Assets<Image>>().init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update,(rebuild_streets,rebuild_planning,planning::amenity::sync).chain());
    app.world_mut().resource_mut::<Atlas>().scale=Scale::Street;app.update();
    let capture=|app:&App|serde_json::to_vec(&ProjectData::capture(app.world().resource::<StreetEditor>(),app.world().resource::<Planning>(),app.world().resource::<Environment>(),app.world().resource::<ImportState>())).map_err(|e|e.to_string());
    let before=capture(&app)?;let d=ProjectData::decode(&before)?;if d.version!=6{return Err("Неправильная версия проекта".into())}
    let count=app.world_mut().query_filtered::<Entity,With<planning::amenity::AmenityVisual>>().iter(app.world()).count();
    if count!=16{return Err(format!("Не все объекты среды визуализированы: {count}"))}
    let proof=app.world_mut().resource_scope(|w,mut p:Mut<Planning>|w.resource_scope(|w,mut s:Mut<StreetEditor>|planning::amenity::exercise_editor(&mut p,&mut s,w.resource::<ImportState>())))?;
    app.update();let after=capture(&app)?;let after_count=app.world_mut().query_filtered::<Entity,With<planning::amenity::AmenityVisual>>().iter(app.world()).count();if after_count+1!=count{return Err("Не удалён визуальный объект".into())}
    ProjectData::decode(&after)?;let mut session=ProjectSession::default();session.reset_history(before.clone(),true);session.observe(after.clone());
    let undo=session.undo.back().ok_or("Нет записи в истории")?;let undone=undo.apply(&after,false)?;let redone=undo.apply(&undone,true)?;if before!=undone||after!=redone{return Err("Ошибка UndoRedo".into())}
    let folder=std::env::temp_dir().join(format!("urbanthat-visual-city-{}",new_id()));std::fs::create_dir(&folder).map_err(|e|e.to_string())?;let file=folder.join("fixture.urbanthat");
    let r=(||{storage::save(&file,&redone,false)?;storage::load(&file)})();let _=std::fs::remove_dir_all(&folder);let (reopened,bytes)=r?;if bytes!=redone||reopened.version!=6{return Err("Ошибка сохранения и открытия".into())}
    let mut lower:serde_json::Value=serde_json::from_slice(&before).map_err(|e|e.to_string())?;lower["version"]=serde_json::json!(5);if ProjectData::decode(&serde_json::to_vec(&lower).unwrap()).is_ok(){return Err("Старое чтение не заблокировано".into())}
    let old=ProjectData::decode(include_bytes!("../tests/fixtures/alder-dune-wiki.urbanthat"))?;if old.version!=4||old.planning.visual_schema(){return Err("Старый проект изменён".into())}
    Ok(serde_json::json!({"version":6,"buildings":7,"asset_mesh_roots_before":count,"asset_mesh_roots_after":after_count,"native_edits":proof,"save_reopen":true,"undo_redo":true,"legacy_v4_unchanged":true,"old_reader_guard":true,"fixture":"fictional software QA city, no factual geography"}))
}
#[test]fn visual_city_native_history(){assert!(check_visual_city().is_ok());}
