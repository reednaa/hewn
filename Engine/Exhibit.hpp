#pragma once
#include "FieldRun.hpp"
#include "ImpactStudy.hpp"
#include "Walker.hpp"
namespace sw {

struct Exhibit {
    ImpactStudy impact;
    bool ready=false,usingTool=false,released=false;
    int count=0,id=-1;
    float elapsed=0,releaseTime=-1;
    V3 site{};
    Eye operatorEye{};
    Walker visitor;
    static bool has(const std::string& shot){
        if(ImpactStudy::has(shot))return true;
        for(const char* q:{"drop","practice","grasscut","bough","pinewind","fern","leafwalk","meadowwalk","stone","landing","canopy","notch","cutaway","specimen","select","inspectbow","frame","roof","timber","buck","haul","start","axe","pick","bow","spade","archery","fell","mine","build","home","inside","pack","materials","craft","fallen","entry","basket","store","notes"})
            if(shot==q)return true;
        return false;
    }
    // The pine beside the outcrop in the landing regression. This selects
    // a specimen. Its broken bonds, direction of fall and contacts are solved.
    static int outcrop(FieldRun& f){
        if(f.w.scene==0){
            f.equip(Item::Axe);
            auto& trees=f.w.forest.trees;
            for(int i=0;i<int(trees.size());i++)
                if(simd_distance(trees[i].base.xz,V2{-13.39f,5.24f})<.12f)
                    return i;
        }
        return f.faceTree();
    }
    void start(World& w,const std::string& shot){
        if(w.study)throw std::runtime_error("A field capture needs natural resources");
        if(ImpactStudy::has(shot)){impact.start(w,shot);ready=true;return;}
        using enum Item;
        FieldRun f{w};
        if(shot=="leafwalk"||shot=="meadowwalk"){
            V2 p=shot=="leafwalk"?V2{w.path(12.2f),12.2f}:V2{-2.1f,10.48f};
            operatorEye={up(p,w.floor(p)+1.58f),0,-.97f};
        }else if(shot=="start"||shot=="materials"||shot=="notes"){
            operatorEye=w.camera(0);
            if(shot=="materials")operatorEye.lookAt(w.survival.focus(0));
        }else{
            if(shot=="craft"||shot=="select"){f.start();f.craft(Stone);f.craft(Cord,2);}
            else f.firstTools();
            if(shot!="grasscut"&&shot!="bough"&&shot!="pinewind"&&shot!="fern"&&shot!="drop"&&shot!="practice"&&shot!="stone"&&shot!="landing"&&shot!="canopy"&&shot!="notch"&&shot!="cutaway"&&shot!="axe"&&shot!="bow"&&shot!="fell"&&shot!="fallen"&&shot!="craft"&&shot!="select"&&shot!="inspectbow"&&shot!="specimen"){
                f.backpack();
                if(shot!="pick"&&shot!="mine"&&shot!="spade"){
                    f.stone();
                    if(shot!="pack"&&shot!="build"&&shot!="timber"&&shot!="buck"&&shot!="haul"){
                        f.house();
                        if(shot!="frame"&&shot!="archery"&&shot!="roof")f.cladding();
                    }
                }
            }
            operatorEye=w.camera(.32f);
            if(shot=="axe"||shot=="pick"||shot=="bow"||shot=="spade"){
                f.equip(shot=="axe"?Axe:shot=="pick"?Pick:shot=="spade"?Spade:Bow);
                if(shot=="bow"){
                    w.actions.use(w,operatorEye);
                    f.eye=operatorEye;
                    f.wait(.84f);
                }
            }else if(shot=="pack"||shot=="basket"||shot=="store"){
                f.collect(Stick,7);f.collect(Fibre,17);f.craft(Cord,3);
                if(shot=="pack")f.collect(Log,3);
                else f.collect(Stone,2);
                f.equip(Count);
                if(shot!="pack"){
                    operatorEye=f.buildingView();
                    auto& plan=w.housing.houses[0].plan;
                    if(!plan.open[0])w.housing.toggleDoor(operatorEye);
                    V2 p=plan.world(.21f,1.01f);
                    operatorEye={up(p,w.floor(p)+1.58f),-.26f,-.67f,69.f};
                    auto& st=w.storage;
                    if(!st.create(w,operatorEye,w.survival.inv))throw std::runtime_error(st.feedback);
                    f.require(st.move(0,w.survival.inv,Stick,2),"store sticks");
                    f.require(st.move(0,w.survival.inv,Stone,2),"store stone");
                    f.require(st.move(0,w.survival.inv,Arrow,2),"store arrows");
                    operatorEye.lookAt(st.focus(0));
                }
            }else if(shot=="timber"||shot=="buck"||shot=="haul"){
                id=f.fell(true);
                if(shot=="buck"){
                    f.faceSection(id);
                    operatorEye=f.eye;
                }else{
                    int i=f.section(id);
                    auto a=f.takeWood(i);
                    if(shot=="haul"){
                        f.equip(Count);
                        operatorEye=f.eye;
                    }else{
                        f.house(1);
                        auto& foot=w.housing.houses.front().plan.stock[0];
                        f.require(std::find(foot.begin(),foot.end(),a)!=foot.end(),"cut timber installed");
                        f.equip(Count);
                        operatorEye=Eye{{-2.29f,w.floor(V2{-2.29f,10.3f})+1.49f,10.3f}};
                        operatorEye.lookAt(up(V2{-.96f,8.2f},w.ground(-.96f,8.2f)+.31f));
                    }
                }
            }else if(shot=="grasscut"||shot=="bough"||shot=="pinewind"||shot=="fern"){
                f.equip(Axe);
                bool grass=shot=="grasscut",small=shot=="fern";
                V2 p=grass?V2{-2.12f,5.85f}:small?V2{-8.494311f,11.535654f}:V2{-5.392250f,11.228230f};
                operatorEye=Eye{up(p,w.floor(p)+(grass?1.13f:1.58f)),
                    grass?0:small?.221679f:-.097360f,grass?-1.18f:small?.342568f:.393724f};
            }else if(shot=="practice"){
                f.eye=w.camera(0);
                id=f.faceTree();
                operatorEye=f.eye;
            }else if(shot=="drop"){
                // A controlled height test. Take a real section cut in
                // this world, suspend it over the same boulder and release.
                f.eye=w.camera(0);
                auto tree=f.fell(true);
                id=f.section(tree);
                f.equip(Count);
                auto& body=w.forest.wood[id];
                auto local=treeparts::frame(body.shape);
                site=V3{-5.187f,3.579f,11.009f};
                auto target=shaping::along(site+Y*1.09f+X*.08f,unit(Z+Y*.029f),X);
                auto rotate=[&](V3 d){return target.direction(local.rotate(d));};
                body.pose={target.origin-rotate(local.center),rotate(X),rotate(Y),rotate(Z)};
                body.motion={};body.leaves={};
                body.resting=true;
                w.forest.landing={};
                w.forest.rebuild();
                operatorEye=f.eye;
            }else if(shot=="stone"||shot=="landing"||shot=="canopy"){
                f.eye=w.camera(0);
                id=outcrop(f);
                site=f.cutSite(w.forest.trees[id]);
                f.weaken(id,w.scene==0?1:0);
                f.equip(Count);
                operatorEye=f.eye;
            }else if(shot=="fell"||shot=="notch"||shot=="cutaway"){
                f.eye=w.camera(0);
                id=shot=="cutaway"?outcrop(f):f.faceTree();
                site=f.cutSite(w.forest.trees[id]);
                // Start filming partway through the actual cut. Keep every
                // released chip and every prior change to the cross section.
                if(shot=="cutaway"&&w.scene==0){
                    for(;count<22&&!w.forest.trees[id].falling()&&!w.forest.trees[id].cut.felled;++count){
                        f.require(f.aimBlow(id,count),"cutaway reach");
                        f.chop();
                    }
                    f.aimBlow(id,count);
                }
                if(shot=="notch"){
                    for(int k=0;k<3&&!w.forest.trees[id].falling();k++){
                        f.require(f.aimBlow(id,k),"notch");
                        f.chop();
                    }
                    f.equip(Count);
                }
                operatorEye=f.eye;
            }else if(shot=="fallen"){
                id=f.fell();
                f.equip(Count);
                operatorEye=f.fallenView(id);
            }else if(shot=="mine"){
                id=f.faceSource(Stone,Pick);
                operatorEye=f.eye;
            }else if(shot=="archery"){
                f.equip(Bow);
                operatorEye=f.buildingView();
                operatorEye.p.z+=3.3f;
                operatorEye.p.y=w.floor(operatorEye.p.xz)+1.58f;
                operatorEye.lookAt(w.housing.gateTarget()+Y*.17f);
            }else if(shot=="inside"||shot=="entry"){
                operatorEye=f.buildingView();
                auto& p=w.housing.houses[0].plan;
                if(shot=="inside"){
                    auto q=p.world(.33f,1.f);
                    operatorEye={up(q,w.floor(q)+1.54f),0.f,-.17f,76.f};
                    w.housing.toggleDoor(f.buildingView());
                }
            }else if(shot=="build"){
                operatorEye=f.buildingView();
                w.actions.buildMode(w);
                w.housing.update(w,operatorEye,w.survival.inv);
                f.supply(w.housing.selected());
                w.actions.buildMode(w);
            }else{
                f.equip(Count);
            }
        }
        w.actions.notice=0;
        w.actions.cues.clear();
        ready=true;
    }
    Eye animate(World& w,const std::string& shot,float t,float dt){
        if(!ready)start(w,shot);
        if(ImpactStudy::has(shot))return impact.frame(w,shot,t,dt);
        auto e=operatorEye;
        if(shot=="leafwalk"||shot=="meadowwalk"){
            bool grass=shot=="meadowwalk";
            float speed=t>.093f&&t<.72f?1.f:0.f;
            if(!grass){
                float z=e.p.z-1.f;
                operatorEye.yaw=atan2f(w.path(z)-e.p.x,1.f);
            }
            visitor.advance(w,operatorEye,{0,speed},!grass,false,dt);
            w.step(operatorEye,dt);
            Eye camera=operatorEye;
            // A low observer follows the simulated feet from behind.
            camera.p+=cross(Y,camera.right())*(-.92f)-Y*.71f;
            camera.pitch=-.65f;
            if(grass)camera.pitch-=.46f*smooth(.64f,.94f,t);
            else camera.pitch+=.67f*smooth(.65f,1.f,t);
            return camera;
        }
        if(shot=="bough"||shot=="fern"||shot=="grasscut"||shot=="pinewind"){
            if(t>=.16f&&!usingTool&&shot!="pinewind"){
                usingTool=w.actions.use(w,e);
                w.actions.releaseUse(w,e);
            }
            if(shot=="pinewind"){
                e.pitch-=.29f;
                e.p+=e.forward()*(.39f*smooth(.12f,.87f,t));
            }else if(shot=="grasscut"){
                e.p.y-=.53f*smooth(.42f,.94f,t);
                e.pitch+=.24f*smooth(.42f,.94f,t);
            }else{
                e.pitch-=.68f*smooth(.37f,.92f,t);
            }
            // Follow the cut after contact. Keep the grip and the gaze in
            // one camera frame, as they are in the live practice modes.
            w.step(e,dt);
            return e;
        }
        if(shot=="drop"){
            elapsed+=dt;
            if(elapsed>=.19f&&!released){
                auto& body=w.forest.wood[id];
                body.wake();
                w.forest.rebuild();released=true;
            }
            V3 center=site+Y*blend(.49f,.035f,smooth(.28f,.97f,elapsed));
            e=Eye{center+radial(t*tau)*1.97f+Y*.273f,0,0,47.f};
            e.lookAt(center);
            w.step(e,dt);
            return e;
        }
        if(shot=="stone"||shot=="landing"||shot=="canopy"){
            // Independent camera positions at the cove. Actions, contact
            // points, branch paths and ground response are never scripted.
            w.step(operatorEye,dt);
            elapsed+=dt;
            auto& tree=w.forest.trees[id];
            V3 rock=w.scene==0?V3{-8.37f,3.65f,5.82f}:site;
            V3 limb=w.scene==0?V3{-9.06f,3.47f,5.56f}:site;
            float azimuth=t*tau;
            V3 center=shot=="stone"?limb:rock;
            float radius=shot=="stone"?1.32f:1.78f;
            if(shot=="canopy"){
                center=tree.base+V3{3.1f,1.03f,.51f};
                radius=3.4f;
            }
            e=Eye{center+radial(azimuth)*radius+Y*(shot=="canopy"?1.75f:.36f),0,0,54.f};
            if(shot=="landing"&&w.scene==0)
                e=Eye{center+radial(1.39f+.18f*t)*.821f+Y*.126f,0,0,52.f};
            e.lookAt(center);
            return e;
        }
        if(shot=="notch"||shot=="fell"||shot=="cutaway"){
            auto& tree=w.forest.trees[id];
            if(shot!="notch"&&elapsed>.19f&&!w.actions.swing&&!tree.falling()&&!tree.cut.felled){
                FieldRun f{w};
                if(f.aimBlow(id,count++)){
                    operatorEye=f.eye;
                    w.actions.use(w,operatorEye);w.actions.releaseUse(w,operatorEye);
                }
            }
            if(releaseTime>0&&w.actions.held==Item::Axe&&!w.actions.swing)
                w.actions.equip(w,Item::Count);
            w.step(operatorEye,dt);
            elapsed+=dt;
            if((tree.falling()||tree.cut.felled)&&releaseTime<0)releaseTime=elapsed;
            if((shot=="fell"||elapsed<1.267f)&&shot!="notch"&&releaseTime<0)return operatorEye;
            if(releaseTime<0||elapsed-releaseTime<.166f){
                float angle=shot=="notch"?blend(.61f,1.72f,t):.81f;
                e=Eye{site+radial(angle)*(shot=="notch"?.624f:.743f)+Y*.087f,0,0,44.f};
                e.lookAt(site+Z*.103f);
            }else{
                float u=smooth(.3f,2.63f,elapsed-releaseTime);
                auto view=tree.base+V3{.11f,tree.height*blend(.46f,.27f,u),blend(.56f,1.14f,u)};
                e=Eye{view+V3{tree.height*blend(.925f,.77f,u),blend(-.31f,.75f,u),tree.height*.506f},0,0,59.f};
                if(shot=="cutaway"&&w.scene==0){
                    view=tree.base+V3{tree.height*.33f,tree.height*.31f,.29f};
                    e=Eye{view+radial(4.38f+.185f*u)*(.85f*tree.height)+Y*1.2f,0,0,60.f};
                }
                e.lookAt(view);
            }
            return e;
        }
        if(shot=="buck"){
            if(!usingTool&&t>.16f){usingTool=w.actions.use(w,e);w.actions.releaseUse(w,e);}
            w.step(e,dt);return e;
        }
        if(shot=="home"||shot=="frame"||shot=="roof"||shot=="build"){
            FieldRun f{w};
            f.eye=f.buildingView();
            if(shot=="build"||shot=="roof"){
                int desired=shot=="build"?std::clamp(int(t*20.f+.2f),0,18):6+std::clamp(int(t*13.f),0,12);
                if(shot=="roof"&&count<6)count=6;
                while(count<desired){
                    if(count>=6){if(!f.lace())break;++count;continue;}
                    f.require(w.actions.build(w,f.eye,false),"filmed placement");
                    ++count;
                    if(count<6){
                        w.housing.update(w,f.eye,w.survival.inv);
                        f.supply(w.housing.selected());
                        if(!w.housing.active)w.actions.buildMode(w);
                    }
                }
            }
            float angle=shot=="home"?blend(-.49f,.215f,smooth(0,1,t)):blend(-.43f,.11f,t);
            V2 p=V2{0,8}+V2{sinf(angle),cosf(angle)}*(shot=="home"?6.71f:7.3f);
            float level=w.housing.houses.empty()?w.ground(0,9.55f)+.25f:w.housing.houses[0].plan.level;
            e=Eye{up(p,level+2.48f+.46f*sinf(pi*t)),0,0,50.f};
            e.lookAt(up(V2{0,8},level+1.62f));
            w.step(shot=="build"&&count<6?f.eye:e,dt);return e;
        }
        if(shot=="fallen")e=FieldRun{w}.fallenView(id,t);
        if(shot=="entry"){
            if(t>.11f&&!usingTool){
                w.actions.interact(w,e);usingTool=true;
            }
            float z=11.5f-3.69f*smooth(.2f,.72f,t);
            e.p={0,w.floor(V2{0,z})+1.58f,z};
            e.pitch=blend(-.36f,.045f,smooth(.0f,.5f,t));
            e.yaw=-pi*.5f*smooth(.6f,.95f,t);
        }else if(shot=="mine"||shot=="archery"){
            if(t>=.125f&&!usingTool){usingTool=w.actions.use(w,e);}
            if(usingTool&&!released&&t>(shot=="archery"?.483f:.213f)){
                w.actions.releaseUse(w,e);released=true;
            }
            if(shot=="archery"){
                float u=smooth(.574f,.934f,t);
                e.p.z-=u*4.1f;
                e.p.y=w.floor(e.p.xz)+1.58f;
                e.lookAt(w.housing.gateTarget());
            }
        }
        w.step(e,dt);
        return e;
    }
};
}
