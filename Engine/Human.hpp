#pragma once
#include "PlayerPhysics.hpp"
#include "Circulation.hpp"

namespace sw::anatomy {

struct Target {const char* label;Part part;V3 at;bool behind=false;};
constexpr Target targets[]={
    {"Left lung",Chest,{-.092f,.042f,0}},{"Right lung",Chest,{.092f,.042f,0}},
    {"Rib cage",Chest,{.083f,.030f,0}},{"Heart",Chest,{-.035f,-.049f,-.050f}},
    {"Liver",Belly,{.066f,.067f,-.020f}},{"Stomach",Belly,{-.047f,.047f,-.036f}},
    {"Spleen",Belly,{-.108f,.068f,0}},{"Left kidney",Belly,{-.060f,.019f,.051f},true},
    {"Right kidney",Belly,{.060f,.019f,.051f},true},{"Intestine",Belly,{.036f,-.047f,0}},
    {"Pelvis",Hips,{.082f,-.046f,0}},{"Bladder",Hips,{0,-.012f,-.037f}},
    {"Left upper arm",LArm,{-.033f,0,0}},{"Right upper arm",RArm,{.033f,0,0}},
    {"Left forearm",LFore,{-.017f,0,0}},{"Right tendon",RFore,{.006f,-.066f,-.020f}},
    {"Left palm",LHand,{-.010f,0,0}},{"Right palm",RHand,{.010f,0,0}},
    {"Left thigh",LThigh,{0,0,0}},{"Right thigh",RThigh,{-.035f,0,-.030f}},
    {"Left knee",LCalf,{0,.185f,-.038f}},{"Right knee",RCalf,{0,.185f,-.038f}},
    {"Left shin",LCalf,{.008f,0,0}},{"Right shin",RCalf,{-.008f,0,0}},
    {"Left foot",LFoot,{0,-.011f,0}},{"Right foot",RFoot,{0,-.011f,0}},
    {"Spine",Belly,{0,.013f,.064f},true},{"Neck",Neck,{.033f,-.003f,0}},
    {"Left eye",Head,{-.032f,0,-.078f}},{"Right eye",Head,{.032f,0,-.078f}},
    {"Skull",Head,{.026f,.045f,0}},{"Airway",Neck,{0,-.003f,-.030f}},
    {"Forearm vein",LFore,{-.018f,.012f,-.034f}}
};
constexpr int targetCount=std::size(targets);
using Pose=std::array<shaping::Frame,Parts>;
struct Human {
    bool active=false,practice=false,inspect=false,inside=false;
    int target=0;
    float orbit=.22f,zoom=1;
    bool vascular=false;
    Blood fluid;
    Circulation circuit;
    PlayerPhysics physics;
    Eye view{};
    Pose pose{},previous{};
    float stride=0,moving=0,crouch=0,reach=0,breath=1,blood=1,internal=0,effort=0;
    // Tissue damage is local and persistent. The same fibre can only
    // lose its remaining strength once, even across multiple sections.
    std::map<int,float> wounds;
    std::map<int,float> fibres;
    std::array<std::array<double,Tissues>,Parts> lost{};
    int lastPart=-1,lastTissue=Air,priority=-1;
    static constexpr float pitch=Forearm::pitch;
    static V3 site(int id){
        return pitch*voronoi::site(V3{float((id&255)-128),float(((id>>16)&255)-128),
                                      float(((id>>8)&255)-128)});
    }
    static int address(int part,V3 p){
        V3 a=voronoi::address(p/pitch);
        return (part<<24)|((int(a.y)+128)<<16)|((int(a.z)+128)<<8)|(int(a.x)+128);
    }
    void damage(int id,Tissue t,float fraction){
        int part=id>>24;
        fluid.dirty=true;
        wounds[id]=fraction;
        auto& d=fibres[((part*Tissues+int(t))<<16)|(id&65535)];
        if(fraction>d){lost[part][t]+=fraction-d;d=fraction;}
    }
    float function(int part,Tissue t,float budget)const{return 1-saturate(lost[part][t]/budget);}
    float sight(int i)const{return function(Head,i?RightEye:LeftEye,9);}
    float pump()const{return function(Chest,Heart,85);}
    float lungs()const{
        return .5f*(function(Chest,LeftLung,125)+function(Chest,RightLung,125))*function(Neck,Throat,32);
    }
    float alert()const{
        return function(Head,Brain,48)*smooth(.19f,.82f,blood)*smooth(.08f,.55f,pump());
    }
    float motor()const{return alert()*function(Neck,Spinal,10);}
    float limb(int p)const{
        float muscle=p==LHand||p==RHand?75.f:360.f;
        return function(p,Muscle,muscle)*function(p,Tendon,12)*function(p,Nerve,10)*function(p,Bone,27);
    }
    float grip(int i)const{return motor()*limb(LArm+i)*limb(LFore+i)*limb(LHand+i);}
    float leg(int i)const{
        return motor()*function(Chest,Spinal,10)*function(Belly,Spinal,10)*function(Hips,Spinal,10)*
            function(Hips,Bone,48)*limb(LThigh+i)*limb(LCalf+i)*limb(LFoot+i);
    }
    float pace()const{
        float left=leg(0),right=leg(1);
        return (.37f*std::max(left,right)+.63f*std::min(left,right))*(.52f+.48f*breath);
    }
    float draw()const{return std::min(grip(0),grip(1))*(.35f+.65f*breath);}
    float vision()const{return .5f*(sight(0)+sight(1))*alert();}
    float leak(bool cavity,Tissue only=Air,int part=-1)const{
        double rate=0;
        int first=part<0?0:part,end=part<0?Parts:part+1;
        for(int i=first;i<end;i++){
            auto& d=lost[i];
            if(!cavity&&only!=Vessel&&only!=Vein)rate+=d[Skin]*.00029+d[Muscle]*.000065;
            if(cavity==(i==Chest||i==Belly||i==Hips)){
                if(only==Air||only==Vessel)rate+=d[Vessel]*.0018;
                if(only==Air||only==Vein)rate+=d[Vein]*.0012;
            }
            if(cavity&&only!=Vessel&&only!=Vein){
                rate+=d[Liver]*.00015+d[Spleen]*.00017+d[Heart]*.0004;
                rate+=(d[LeftKidney]+d[RightKidney])*.00010+(d[LeftLung]+d[RightLung])*.00004;
                rate+=(d[Stomach]+d[Bowel]+d[Bladder])*.000023;
            }
        }
        return float(rate);
    }
    void openings(){
        fluid.holes.clear();
        for(auto [id,loss]:wounds){
            int k=id>>24;
            V3 p=site(id);
            if(sections()[k].at(p)==Skin)fluid.open(k,p,skinNormal(k,p),loss);
        }
        for(auto [id,loss]:wounds){
            int k=id>>24;
            V3 p=site(id);auto kind=sections()[k].at(p);
            if(kind>=Heart||kind==Vessel){
                fluid.connect(k,p,loss*(kind==Vessel||kind==Vein?7.f:.24f));
            }
        }
        fluid.dirty=false;
    }
    void advance(float dt,bool pulling){
        if(fluid.dirty)openings();
        if(active){
            auto& grid=circulation();
            fluid.init(grid,blood,internal);
            circuit.pump(fluid,dt,pump(),effort,lost);
            if(!wounds.empty())for(int i=0;i<Parts;i++){
                auto flow=[&](Circulation::Lane lane,Tissue type){
                    float cavity=leak(true,type,i);
                    circuit.spill(fluid,i,lane,leak(false,type,i)+.32f*cavity,.68f*cavity,dt);
                };
                flow(Circulation::Arterial,Vessel);
                flow(Circulation::Venous,Vein);
                flow(Circulation::Capillary,Muscle);
            }
            blood=float(fluid.remaining)/grid.cells.size();
            internal=float(fluid.inside)/grid.cells.size();
        }
        float oxygen=lungs()*pump()*blood;
        float demand=.066f*effort+(pulling?.073f:0);
        breath=saturate(breath+dt*(.32f*(oxygen-breath)-demand*(1-oxygen)));
    }
    const char* status()const{
        if(alert()<=0)return "Unconscious";
        if(motor()<=0)return "Paralysed";
        if(vision()<.95f)return "Vision impaired";
        if(leg(0)==0&&leg(1)==0)return "Legs unresponsive";
        if(leg(0)<.9f||leg(1)<.9f)return leg(0)<leg(1)?"Left leg weak":"Right leg weak";
        if(grip(0)<.9f||grip(1)<.9f)return grip(0)<grip(1)?"Bow hand weak":"Draw hand weak";
        if(pump()<.97f)return "Weak pulse";
        if(lungs()<.97f)return "Short of breath";
        if(leak(true)>.0003f)return "Internal bleeding";
        return wounds.empty()?"Uninjured":"Bleeding";
    }
    V3 mark()const{auto& t=targets[target];return pose[t.part].point(t.at);}
    Eye camera()const{
        Eye e=view;
        if(!inspect)return e;
        V3 center=pose[Hips].origin-Y*.041f;
        center=blend(center,mark(),saturate(1.5f*(1-zoom)));
        V3 r=view.right(),f=cross(Y,r);
        float lift=.16f;
        if(physics.falling)lift+=1.62f*smooth(.69f,1.42f,view.p.y-pose[Hips].origin.y);
        e.p=center+((cosf(orbit)*f+sinf(orbit)*r)*2.76f+Y*lift)*zoom;
        e.fov=44;e.lookAt(center);
        return e;
    }
    void place(Eye eye,V3 left={},V3 right={},float hold=0){
        previous=pose;view=eye;
        V3 x=eye.right(),z=cross(x,Y);
        float lean=.165f*smooth(.25f,1.42f,-eye.pitch);
        V3 root=eye.p+z*(.065f+lean);
        float limp=moving*.032f*(leg(0)-leg(1))*cosf(stride);
        auto core=[&](int p,float y,float back=0){pose[p]={root+Y*(y+limp)+z*back,x,Y,z};};
        core(Hips,-.688f,crouch*.38f);
        core(Belly,-.509f,crouch*.22f-lean*.17f);
        core(Chest,-.288f,crouch*.10f-lean*.43f);
        core(Neck,-.122f,-lean*.80f);
        pose[Head]={eye.p-eye.forward()*.079f,x,eye.top(),-eye.forward()};
        auto pair=[&](int p,V3 high,V3 mid,V3 low){
            pose[p]=shaping::along((high+mid)*.5f,high-mid,x);
            pose[p+2]=shaping::along((mid+low)*.5f,mid-low,x);
        };
        for(int i=0;i<2;i++){
            float side=i?1.f:-1.f;
            float swing=side*sinf(stride)*moving;
            float upstep=std::max(0.f,side*cosf(stride))*moving*leg(i);
            V3 hip=pose[Hips].origin+x*(side*.088f)-Y*.035f;
            V3 ankle=root+x*(side*.118f)-Y*(1.492f-crouch-.096f*upstep)-z*(.037f+.22f*swing*(.4f+.6f*leg(i)));
            V3 knee=(hip+ankle)*.5f-z*sqrtf(std::max(.0001f,.16f-.25f*simd_distance_squared(hip,ankle)));
            pair(LThigh+i,hip,knee,ankle);
            pose[LFoot+i]={ankle-Y*.040f-z*.065f,x,Y,z};
            V3 shoulder=pose[Chest].origin+x*(side*.183f)+Y*.092f;
            shoulder+=hold*z*(i?.025f:-.052f)*grip(i);
            float strength=grip(i);
            V3 wrist=shoulder+x*(side*(.065f+.089f*strength))-Y*(.575f-.042f*strength)
                     +z*(.145f*swing-.049f)*strength;
            V3 aim=i?right:left;
            float lift=hold*smooth(0,.35f,strength);
            V3 palm=i?x:z;
            wrist=blend(wrist,aim+palm*.052f,lift);
            V3 axis=unit(wrist-shoulder);
            V3 fold=blend(z+x*(.55f*side),i?x*side+z*.45f:-Y+x*side*.38f,lift);
            V3 bend=unit(fold-axis*simd_dot(fold,axis));
            V3 elbow=blend(shoulder,wrist,.53f)+bend*sqrtf(std::max(.0001f,.29f*.29f-.25f*simd_distance_squared(shoulder,wrist)));
            pair(LArm+i,shoulder,elbow,wrist);
            V3 fingers=unit(blend(-axis,palm,lift));
            pose[LHand+i]=shaping::along(wrist-fingers*.046f,fingers,lift>.5f?Y:x);
        }
    }
    void start(Eye eye,bool trial){
        active=true;practice=inspect=trial;
        fluid.init(circulation(),blood,internal);
        circuit.init(fluid);
        place(eye);previous=pose;
    }
    struct Passage {
        float initial=0,energy=0;
        int part=-1;
        V3 anchor{};
        std::array<float,Parts> spent{};
        std::array<V3,Parts> center{};
    };
    void transfer(const Passage& path,V3 velocity,float kg){
        if(path.initial<=0||kg<=0)return;
        float speed=simd_length(velocity);
        float momentum=kg*speed*(1-sqrtf(path.energy/path.initial));
        for(int i=0;i<Parts;i++)if(path.spent[i]>0){
            float share=path.spent[i]/std::max(.000001f,path.initial-path.energy);
            physics.impact(i,pose[i],path.center[i]/path.spent[i],unit(velocity)*(momentum*share),
                           path.spent[i],speed);
        }
    }
    // Viscous runoff follows the moving section until the liquid reaches
    // an edge or pulls far enough away to detach. Preserve tangential motion.
    bool runoff(V3& next,Blood::Drop& drop,float dt)const{
        int i=drop.part;
        auto& shape=sections()[i];
        V3 p=shaping::inversePoint(pose[i],next);
        if(drop.age>.84f||p.y<=shape.rings.front().y||p.y>=shape.rings.back().y)return false;
        auto r=shape.slice(p.y);
        V3 radial={p.x,0,p.z-r.back};
        float f=sqrtf(sq(radial.x/r.x)+sq(radial.z/r.z));
        if(f<.1f)return false;
        V3 local=radial/f+V3{0,p.y,r.back};
        if(simd_distance_squared(p,local)>sq(.019f))return false;
        V3 normal=pose[i].direction(skinNormal(i,local));
        V3 at=pose[i].point(local),motion=(at-previous[i].point(local))/dt;
        V3 relative=drop.v-motion;
        if(simd_length_squared(relative)>sq(1.8f))return false;
        float drag=16+7*Blood::random(drop.seed+47);
        drop.v=motion+(relative-normal*simd_dot(relative,normal))/(1+drag*dt);
        next=at+normal*.005f;
        return true;
    }
    // Project a droplet out of material it strikes, losing normal speed
    // while gravity can still pull it down the moving surface.
    void contact(V3& next,Blood::Drop& drop,float dt)const{
        if(drop.film&&runoff(next,drop,dt))return;
        drop.film=false;
        auto& velocity=drop.v;
        for(int i=0;i<Parts;i++){
            auto& shape=sections()[i];
            V3 p=shaping::inversePoint(pose[i],next);
            if(simd_any(simd_abs(p)>shape.bounds+.006f)||p.y<shape.rings.front().y||p.y>shape.rings.back().y)continue;
            auto r=shape.slice(p.y);
            V3 radial={p.x,0,p.z-r.back};
            float f=sqrtf(sq(radial.x/r.x)+sq(radial.z/r.z));
            if(f>=1.05f||f<.00001f)continue;
            V3 local=radial/f+V3{0,p.y,r.back};
            V3 normal=pose[i].direction(skinNormal(i,local));
            V3 surface=pose[i].point(local);
            V3 shift=surface-previous[i].point(local);
            V3 move=shift/std::max(dt,simd_length(shift)*.33f);
            V3 relative=velocity-move;
            if(simd_dot(relative,normal)>=0)continue;
            next=surface+normal*.004f;
            velocity=move+.77f*(relative-normal*(1.08f*simd_dot(relative,normal)));
        }
    }
    // Intersect each moving section in local coordinates, then visit all
    // candidate intervals in flight order. A rear arm cannot shield a chest.
    template<class OnEntry>
    Passage sweep(V3 start,V3 end,float fraction,float edge,OnEntry enter){
        struct Span {int part;V3 a,d,across;float first,last;};
        std::array<Span,Parts> spans;
        Passage pass;
        int count=0;
        float begin=1,finish=0,length=0;
        for(int p=0;p<Parts;p++){
            V3 a=shaping::inversePoint(previous[p],start);
            V3 d=(shaping::inversePoint(pose[p],end)-a)*fraction;
            V3 bounds=sections()[p].bounds+(edge+pitch);
            if(simd_any(simd_min(a,a+d)>bounds)||simd_any(simd_max(a,a+d)<-bounds))continue;
            float first=0,last=1;
            for(int j=0;j<3;j++){
                if(fabsf(d[j])<1.e-7f)continue;
                float u=(-bounds[j]-a[j])/d[j],v=(bounds[j]-a[j])/d[j];
                first=std::max(first,std::min(u,v));last=std::min(last,std::max(u,v));
            }
            if(first>=last)continue;
            begin=std::min(first,begin);finish=std::max(last,finish);
            float len=simd_length(d);length=std::max(length,len);
            spans[count++]={p,a,d,unit(cross(d,fabsf(d.y)<.98f*len?Y:X))*edge,first,last};
        }
        if(!count||length<1.e-7f)return pass;
        int steps=std::max(1,int(ceilf((finish-begin)*length/(pitch*.42f))));
        for(int i=0;i<steps;i++){
            float t=blend(begin,finish,(i+.5f)/steps);
            for(float side:{0.f,-1.f,1.f})for(int k=0;k<count;k++){
                auto& span=spans[k];
                if(t<span.first||t>span.last)continue;
                V3 at=span.a+t*span.d;
                int id=address(span.part,at+side*span.across);
                auto old=wounds.find(id);
                float paid=old==wounds.end()?0:old->second;
                if(paid>=1)break;
                Tissue tissue=sections()[span.part].at(site(id));
                if(tissue==Air)continue;
                if(!pass.initial){
                    pass.initial=pass.energy=enter(t);
                    if(pass.energy<=0)return pass;
                }
                int rank=tissue>=Spinal&&tissue!=Vein?5:tissue==Vein||tissue==Nerve||tissue==Tendon||tissue==Vessel?4:
                         tissue==Bone?3:tissue==Muscle?2:1;
                if(rank>priority){priority=rank;lastPart=span.part;lastTissue=tissue;}
                float work=materials[tissue].work,cost=work*(1-paid);
                float used=std::min(cost,pass.energy);
                pass.spent[span.part]+=used;
                pass.center[span.part]+=used*at;
                if(tissue==Skin)circuit.channels[Circulation::node(span.part,Circulation::Capillary)].leak+=1.35f*used/work;
                if(cost>=pass.energy){
                    damage(id,tissue,std::min(1.f,paid+pass.energy/work));
                    pass.energy=0;pass.part=span.part;pass.anchor=at;
                    return pass;
                }
                damage(id,tissue,1);
                pass.energy-=cost;
                break;
            }
        }
        return pass;
    }
};
}
