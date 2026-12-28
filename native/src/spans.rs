use super::*;

struct Frame<'a,'b,'c>{
    commands:&'a mut Commands<'b,'c>,
    cube:&'a Handle<Mesh>,
    steel:&'a Handle<StandardMaterial>,
    concrete:&'a Handle<StandardMaterial>,
}
impl Frame<'_, '_, '_>{
    fn member(&mut self,a:Vec3,b:Vec3,w:f32,h:f32,concrete:bool){
        let v=b-a;
        if v.length_squared()<0.00001{return}
        let mat=if concrete{self.concrete}else{self.steel};
        self.commands.spawn((PlanMesh,TransportPart,Mesh3d(self.cube.clone()),MeshMaterial3d(mat.clone()),
            Transform::from_translation((a+b)*0.5).with_rotation(Quat::from_rotation_arc(Vec3::Z,v.normalize()))
                .with_scale(Vec3::new(w,h,v.length()))));
    }
}

pub(super) fn build(c:&mut Commands,cube:&Handle<Mesh>,steel:&Handle<StandardMaterial>,
    roof:&Handle<StandardMaterial>,lamp:&Handle<StandardMaterial>,s:&Structure,joins:[f32;2],quality:u8){
    let mut f=Frame{commands:c,cube,steel,concrete:roof};
    let len=s.a.distance(s.b);
    let d=(s.b-s.a)/len;
    let n=d.perp();
    let w=s.profile.total();
    let pt=|u:f32,x:f32,y:f32|{
        let p=s.a.lerp(s.b,u)+n*x;
        Vec3::new(p.x,s.level(u*len,joins)+0.12+y,p.y)
    };
    let rim=w*0.5+0.18;
    let rise=(len*0.16).clamp(5.,48.);
    let bays=(len/s.span.max(6.)).ceil().clamp(2.,512.) as usize;
    let count=(len/24.).ceil().clamp(1.,120.) as usize;
    for side in [-1.,1.]{
        let x=rim*side;
        let edge=|u:f32,y:f32|pt(u,x,y);
        for i in 0..count{
            let u=(i as f32+0.5)/count as f32;
            if s.style>=7 && (u-0.5).abs()<0.15{continue}
            let base=pt(u,side*(w/2.-0.28),0.18);
            let high=base+Vec3::Y*5.4;
            let head=high-Vec3::new(n.x,0.,n.y)*side*1.1;
            f.member(base,high,0.10,0.10,false);
            f.member(high,head,0.09,0.09,false);
            f.commands.spawn((PlanMesh,TransportPart,LampLens,Mesh3d(cube.clone()),MeshMaterial3d(lamp.clone()),
                Transform::from_translation(head).with_scale(Vec3::new(0.52,0.13,0.34))));
            if quality>0 {f.commands.spawn((PlanMesh,StreetLight,PointLight{intensity:0.,range:24.,radius:0.22,
                color:Color::srgb(1.,0.87,0.68),shadows_enabled:false,..default()},Transform::from_translation(head-Vec3::Y*0.2)));}
        }
        match s.style{
            1|5=>{
                let towers:&[f32]=if len<95. && s.style==1{&[0.5]}else{&[0.28,0.72]};
                for &u in towers{
                    let foot=edge(u,-s.level(u*len,joins)-0.12);
                    f.member(foot,edge(u,0.),1.1,1.1,true);
                    f.member(foot,foot+Vec3::Y*0.55,2.4,2.4,true);
                    f.member(edge(u,-s.deck),edge(u,rise),0.88,0.88,true);
                    if side>0.{
                        for y in [-s.deck,rise*0.83]{
                            if y>0. && y<5.6{continue}
                            f.member(edge(u,y),pt(u,-x,y),0.72,0.72,true);
                        }
                    }
                    if s.style==1{
                        for sign in [-1.,1.]{
                            let run=if towers.len()==1{0.47}else if (u-0.5)*sign>0.{0.265}else{0.215};
                            for j in 1..=9{
                                let t=j as f32/9.;
                                f.member(edge(u,rise*(0.62+0.38*t)),edge(u+sign*run*t,0.23),0.085,0.085,false);
                            }
                        }
                    }
                }
                if s.style==5{
                    let cable=|u:f32|{
                        let t=((u-0.5).abs()/0.22).min(1.);
                        let y=if (0.28..=0.72).contains(&u){0.2+0.8*t*t}else{(u.min(1.-u)/0.28).powi(2)};
                        edge(u,rise*y+0.2)
                    };
                    for j in 0..50{
                        let u=j as f32/50.;
                        f.member(cable(u),cable(u+0.02),0.26,0.26,false);
                        if j%2==1{f.member(cable(u),edge(u,0.1),0.07,0.07,false);}
                    }
                }
            }
            2|6=>{
                let truss=|u:f32|{
                    let t=(u*bays as f32).fract();
                    let h=if s.style==2{5.8+1.6*4.*t*(1.-t)}
                        else{1.2+rise*0.6*(1.-((u-0.5).abs()-0.23).abs()/0.27).max(0.)};
                    edge(u,h)
                };
                let cells=if s.style==2{bays*6}else{24};
                for k in 0..cells{
                    let u=k as f32/cells as f32;
                    let v=(k+1) as f32/cells as f32;
                    f.member(edge(u,0.),edge(v,0.),0.36,0.36,false);
                    f.member(truss(u),truss(v),0.33,0.33,false);
                    f.member(edge(u,0.),truss(u),0.21,0.21,false);
                    let (lo,hi)=if k%2==0{(u,v)}else{(v,u)};
                    f.member(edge(lo,0.),truss(hi),0.21,0.21,false);
                    if s.style==2 && side>0.{
                        f.member(truss(u),truss(u)-Vec3::new(n.x,0.,n.y)*2.*x,0.23,0.23,false);
                        f.member(truss(u),truss(v)-Vec3::new(n.x,0.,n.y)*2.*x,0.13,0.13,false);
                    }
                }
                f.member(edge(1.,0.),truss(1.),0.23,0.23,false);
                if s.style==6{for u in [0.27,0.73]{f.member(edge(u,-s.level(u*len,joins)),edge(u,0.),1.4,1.4,true);}}
            }
            3|4=>{
                let arch=|u:f32|if s.style==4 {edge(u,4.*rise*u*(1.-u))}
                    else{edge(u,-s.deck-(s.height-s.deck).max(0.)*(2.*u-1.).powi(2))};
                for j in 0..32{
                    let u=j as f32/32.;
                    f.member(arch(u),arch(u+1./32.),0.56,0.56,s.style==3);
                    if j%2==0{f.member(arch(u),edge(u,0.),0.16,0.16,s.style==3);}
                }
            }
            7|8=>{
                for u in [0.35,0.65]{
                    f.member(edge(u,-s.level(u*len,joins)),edge(u,0.65),1.25,1.25,true);
                    f.member(edge(u,0.6),pt(u,x*0.84,0.6),0.8,0.8,false);
                }
            }
            _=>{}
        }
    }
    if s.raised(){
        for (u,sign) in [(0.35,1.),(0.65,-1.)]{
            let start=pt(u,0.,0.);
            let travel=Vec3::new(d.x,0.,d.y)*sign;
            let end=start+(travel*0.42262+Vec3::Y*0.90631)*len*0.15;
            let rot=Quat::from_rotation_y(travel.x.atan2(travel.z))*Quat::from_rotation_x(-65_f32.to_radians());
            f.commands.spawn((PlanMesh,TransportPart,Mesh3d(cube.clone()),MeshMaterial3d(steel.clone()),
                Transform::from_translation((start+end)*0.5).with_rotation(rot).with_scale(Vec3::new(w,s.deck,len*0.15))));
            for sign in [-1.,1.]{
                let offset=rot*Vec3::new(sign*(w/2.-0.2),s.deck/2.+1.,0.);
                f.member(start+offset,end+offset,0.12,0.12,false);
                for k in 0..=6{let p=start.lerp(end,k as f32/6.)+offset;f.member(p,p-rot*Vec3::Y,0.09,0.09,false);}
            }
        }
    }
}
