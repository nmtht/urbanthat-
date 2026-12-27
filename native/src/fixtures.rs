use super::*;

pub fn seed_benchmark(plan: &mut Planning, n: usize) -> f32 {
    assert!([1000, 10000, 50000].contains(&n));
    let cols = (n as f32).sqrt().ceil() as usize;
    let span = cols as f32 * 36.;
    *plan = Planning::default();
    for i in 0..n {
        let p = Vec2::new((i%cols) as f32, (i/cols) as f32)*36. - Vec2::splat(span/2.);
        let w = 14. + (i%5) as f32;
        let h = 16. + (i%7) as f32;
        let ring = vec![p,p+Vec2::new(w,0.),p+Vec2::new(w,h),p+Vec2::new(0.,h)];
        plan.existing_footprints.push(ring.clone());
        plan.imported_buildings.push((ring,3.2*(3+i%9) as f32));
    }
    span
}

#[test]
#[ignore = "explicit load test"]
fn engine_load() {
    for n in [1000,10000,50000] {
        let mut app = App::new();
        app.init_resource::<Atlas>().init_resource::<StreetEditor>()
            .init_resource::<Planning>().init_resource::<Environment>()
            .init_resource::<VisualLibrary>().init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>().init_resource::<Assets<StandardMaterial>>()
            .add_systems(Update,rebuild_planning);
        app.world_mut().resource_mut::<Atlas>().scale=Scale::District;
        app.world_mut().resource_mut::<StreetEditor>().quality=0;
        seed_benchmark(&mut app.world_mut().resource_mut::<Planning>(),n);
        let mut samples=Vec::new();
        for step in 0..6 {
            if step>0 {
                let mut p=app.world_mut().resource_mut::<Planning>();
                p.imported_buildings[n/2].1+=3.2;
                p.dirty=true;
            }
            let start=std::time::Instant::now();
            app.update();
            samples.push(start.elapsed().as_secs_f64()*1000.);
            let p=app.world().resource::<Planning>();
            assert_eq!(p.buildings.len(),n);
            assert_eq!(p.building_ids.len(),n);
            assert_eq!(p.buildings[n/2].height,p.imported_buildings[n/2].1);
        }
        let cold=samples.remove(0);
        samples.sort_by(f64::total_cmp);
        println!("ENGINE n={n} cold_ms={cold:.2} edit_median_ms={:.2} edit_max_ms={:.2}",samples[2],samples[4]);
    }
}

#[test]
fn edit_keeps_neighbor_meshes_and_plan_releases_volumes() {
    let mut app=App::new();
    app.init_resource::<Atlas>().init_resource::<StreetEditor>()
        .init_resource::<Planning>().init_resource::<Environment>()
        .init_resource::<VisualLibrary>().init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<Image>>().init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update,rebuild_planning);
    app.world_mut().resource_mut::<Atlas>().scale=Scale::District;
    app.world_mut().resource_mut::<StreetEditor>().quality=0;
    seed_benchmark(&mut app.world_mut().resource_mut::<Planning>(),1000);
    let residents=|app:&mut App|{
        let w=app.world_mut();
        let mut q=w.query_filtered::<Entity,With<tiles::Resident>>();
        q.iter(w).collect::<std::collections::HashSet<_>>()
    };
    app.update();
    let before=residents(&mut app);
    assert!(!before.is_empty());
    let mut p=app.world_mut().resource_mut::<Planning>();
    p.imported_buildings[10].1+=2.;
    p.dirty=true;
    app.update();
    let edited=residents(&mut app);
    let common=before.intersection(&edited).count();
    assert!(common>before.len()/2 && common<before.len());
    app.world_mut().resource_mut::<Atlas>().scale=Scale::Plan;
    app.update();
    assert!(residents(&mut app).is_empty());
    assert_eq!(app.world().resource::<Planning>().buildings.len(),1000);
    app.world_mut().resource_mut::<Atlas>().scale=Scale::District;
    app.update();
    assert_eq!(residents(&mut app).len(),edited.len());
}
