#pragma once
#include "World.hpp"
#include <stdexcept>

namespace sw {

// Staging for deterministic captures and integration tests. Camera cuts
// skip travel. Each interaction still checks aim, reach, tools and capacity.
struct FieldRun {
    World& w;
    Eye eye;
    int visits=0;
    explicit FieldRun(World& world):w(world),eye(w.camera(0)){}
    void require(bool ok,const std::string& what) const{
        if(!ok)throw std::runtime_error("Field run failed at "+what+" ("+w.actions.message+")");
    }
    Eye quarry()const{
        // A crouching player facing a sunlit natural stone. The same
        // position is reused for each swing, even as the surface recedes.
        V2 q{7.383819f,1.499374f};
        return Eye{up(q,w.floor(q)+1.13f),.923688f,-.468389f};
    }
    Eye buildingView() const{return Eye{{0,w.ground(0,11.5f)+1.58f,11.5f},0,-.36f};}
    void wait(float seconds){
        for(int i=0;i<int(ceilf(seconds*60.f));i++)w.step(eye,1./60.);
    }
    void equip(Item item){require(w.actions.equip(w,item),itemName(item));}
    void craft(Item item,int count=1){
        for(int i=0;i<count;i++)require(w.actions.craft(w,item),itemName(item));
    }
    int faceSource(Item item,Item tool=Item::Count){
        auto& s=w.survival;
        equip(tool);
        int best=-1;
        float distance=INFINITY;
        Eye pos{};
        for(int id=0;id<int(s.nodes.size());id++){
            const auto& node=s.nodes[id];
            if(!s.active(id)||node.item()!=item||node.tool!=tool)continue;
            float score=simd_distance_squared(s.focus(id),eye.p);
            if(score>=distance)continue;
            for(int b=validItem(tool)?0:-1;b<16;b++){
                Eye e{};
                if(b<0)e=s.approach(w,id);
                else{
                    V2 q=node.p.xz+radial(b*pi/8.f).xz*(validItem(tool)?.69f:1.4f);
                    if(fabsf(q.x)>17.7f||q.y< -1.5f||q.y>21.9f)continue;
                    e.p=up(q,w.floor(q)+(validItem(tool)?1.13f:1.58f));
                    e.lookAt(s.focus(id));
                }
                if(w.housing.doorNear(e)||w.actions.resource(w,e)!=id)continue;
                if(simd_distance(w.constrain(e.p.xz,e.p.xz),e.p.xz)>.02f)continue;
                if(validItem(tool)){
                    bool reachable=false;
                    for(auto& object:node.objects){
                        auto frame=forage::restingFrame(node,*object,{});
                        e.lookAt(frame.origin+Y*.015f);
                        auto h=forecast(e);
                        if(h.surface!=Impact::Source||h.source!=id)continue;
                        EdgeContact load(w.actions.edge,h,tool);
                        auto first=s.contact(id,h.face);
                        if(first.object&&load.normal>first.object->grams*.006f&&load.pressure>1.3e6f){
                            reachable=true;break;
                        }
                    }
                    if(!reachable)continue;
                }
                pos=e;distance=score;best=id;
                break;
            }
        }
        require(best>=0,std::string("find ")+itemName(item));
        eye=pos;
        return best;
    }
    void collect(Item item,int total,Item tool=Item::Count){
        auto& bag=w.survival.inv;
        while(!bag.has(item,total)){
            int old=bag.count(item);
            faceSource(item,tool);
            if(validItem(tool)){
                require(w.actions.use(w,eye),"swing");
                w.actions.releaseUse(w,eye);
                wait(.57f);
            }else require(w.actions.interact(w,eye),"gather");
            require(bag.count(item)>old,std::string("collect ")+itemName(item));
            visits++;
        }
    }
    void start(){
        for(int id:{0,1,2}){
            eye.lookAt(w.survival.focus(id));
            require(w.actions.resource(w,eye)==id,"look at starter material "+std::to_string(id));
            require(w.actions.interact(w,eye),"starter pickup");
            visits++;
        }
    }
    void firstTools(){
        using enum Item;
        start();
        craft(Stone);craft(Cord,4);craft(Axe);craft(Bow);craft(Arrow);
    }
    void backpack(){
        using enum Item;
        collect(Stick,6);collect(Stone,3);collect(Fibre,18);
        craft(Cord,6);craft(Pack);craft(Stone,2);
        craft(Pick);craft(Spade);
    }
    void stone(){
        collect(Item::Stone,4,Item::Pick);
    }
    void supply(HousePart part){
        for(auto s:houseCost(part)){
            if(s.item==Item::Cord){
                int missing=s.count-w.survival.inv.count(s.item);
                if(missing>0){collect(Item::Fibre,missing*2);craft(Item::Cord,missing);}
            }
        }
        for(auto s:houseCost(part))
            collect(s.item,s.count,Item::Count);
    }
    void fit(){
        supply(w.housing.selected());
        eye=buildingView();
        if(!w.housing.active)require(w.actions.buildMode(w),"build mode");
        require(w.actions.build(w,eye,false),"place");
        w.step(eye,1./60.);
    }
    void house(int count=6){
        for(int i=0;i<count;i++){
            eye=buildingView();
            if(!w.housing.active)require(w.actions.buildMode(w),"build mode");
            w.housing.update(w,eye,w.survival.inv);
            fit();
        }
        if(count==6)require(w.housing.sheltered(V2{0,8}),"finished shelter");
    }
    bool woodView(int id,int limb,float s,Eye& out)const{
        const auto& body=w.forest.wood[id];
        if(!body.resting)return false;
        const auto& seg=body.shape.limbs[limb];
        V3 a=body.pose.point(seg.a),b=body.pose.point(seg.b);
        V3 q=blend(a,b,s);
        float direction=atan2f(b.z-a.z,b.x-a.x);
        for(float d:{1.24f,.82f,1.74f})for(int k=0;k<12;k++){
            float angle=direction+pi*(.5f+k/6.f);
            V2 p=q.xz+radial(angle).xz*d;
            if(fabsf(p.x)>17.92f||p.y< -1.63f||p.y>21.91f)continue;
            if(simd_distance_squared(w.constrain(p,p),p)>.0004f)continue;
            Eye test{up(p,w.floor(p)+1.58f)};
            test.lookAt(q);
            if(w.housing.doorNear(test)||w.storage.target(w,test)>=0||w.actions.embedded(w,test)>=0)continue;
            auto hit=w.actions.downed(w,test);
            if(hit.body!=id||hit.plane.limb!=limb||!hit.plane.valid())continue;
            if(fabsf(hit.plane.along-s)*simd_distance(a,b)>.17f)continue;
            out=test;
            return true;
        }
        return false;
    }
    int bodyOf(uint64_t tree,bool trunk=true)const{
        for(int i=0;i<int(w.forest.wood.size());i++){
            auto& m=w.forest.wood[i].shape;
            if(m.treeId==tree&&treeparts::measure(m).trunk==trunk)return i;
        }
        return -1;
    }
    // Kneel alongside the actual fallen trunk. Look for a reachable face
    // near the working line as subsequent blows expose new surfaces.
    bool aimSection(int index,float length,int pass){
        auto& body=w.forest.wood[index];
        const auto& stem=body.shape.limbs.front();
        V3 a=body.pose.point(stem.a),b=body.pose.point(stem.b);
        V3 axis=unit(b-a);
        V3 q=a+axis*std::min(length,simd_distance(a,b)*.86f);
        float angle=atan2f(axis.z,axis.x)+pi*(.5f+(pass/3)%2);
        float best=-1;
        for(int k=0;k<30;k++){
            int j=(k/2+pass*3)%15;
            float orient=angle+pi*(k%2)+.145f*(j%5-2);
            float d=.40f+.17f*(j/5);
            V2 p=q.xz+radial(orient).xz*d;
            if(simd_distance_squared(w.constrain(p,p),p)>.0004f)continue;
            Eye test{up(p,w.floor(p)+1.13f)};
            test.lookAt(q+axis*((pass%3-1)*.014f));
            auto hit=forecast(test);
            if(hit.body!=index||wood::selectedLimb(body.shape,hit.face)!=0)continue;
            float error=fabsf(simd_dot(hit.point-q,axis));
            if(error>.115f||hit.energy<1.f)continue;
            float score=hit.energy/(1+error*23.f);
            if(score<best)continue;
            eye=test;
            best=score;
            if(best>21.f)break;
        }
        return best>0;
    }
    float workingLine=0;
    int faceSection(int tree,float length=1.07f){
        equip(Item::Axe);
        int index=bodyOf(w.forest.trees[tree].shape.treeId);
        require(index>=0,"locate the fallen tree");
        auto& first=w.forest.wood[index].shape.limbs.front();
        float total=simd_distance(first.a,first.b);
        for(float offset:{0.f,-.10f,.10f,-.21f,.22f,-.31f,.41f}){
            workingLine=std::clamp(length+offset,.77f,.88f*total);
            if(aimSection(index,workingLine,0))return index;
        }
        throw std::runtime_error("Cannot reach the trunk between the forks");
    }
    int section(int tree,float length=1.07f){
        int index=faceSection(tree,length);
        auto& f=w.forest;
        auto original=f.wood[index].id;
        for(int pass=0;pass<35&&f.wood[index].id==original;pass++){
            require(aimSection(index,workingLine,pass),"reach lower fibres");
            chop();
            for(int k=0;k<600&&!f.wood[index].resting;k++)w.step(eye,1./60.);
        }
        require(f.wood[index].id!=original,"remaining fibres parted");
        for(int i=0;i<850&&!f.wood[index].resting;i++)w.step(eye,1./60.);
        require(f.wood[index].resting,"section rests");
        return index;
    }
    ArtifactRef takeWood(int index){
        auto& wood=w.forest.wood[index];
        auto id=wood.id;
        bool found=false;
        for(float s:{.44f,.28f,.57f,.16f,.79f})if(woodView(index,0,s,eye)){found=true;break;}
        require(found,"get a grip on the wood");
        require(w.actions.interact(w,eye),"lift section");
        auto part=w.survival.inv.find(id);
        require(bool(part),"same section in hand");
        ++visits;
        return part;
    }
    void gatherBrush(){
        equip(Item::Count);
        float nearest=INFINITY;
        int index=-1;
        for(int j=0;j<int(w.forest.wood.size());j++){
            auto& body=w.forest.wood[j];
            if(!body.resting||body.shape.limbs.front().role==TreeRole::Trunk)continue;
            auto& root=body.shape.limbs.front();
            float d=simd_distance_squared(body.pose.point(root.a),eye.p);
            if(d>=nearest||body.grams>w.survival.inv.capacity()-w.survival.inv.grams())continue;
            auto obj=body.record?body.record:treeparts::toArtifact(body.shape,body.id);
            if(!obj||!Housing::fitsBrush(*obj)||!w.survival.inv.canPut(obj))continue;
            Eye test;
            if(!woodView(j,0,.44f,test)&&!woodView(j,0,.28f,test))continue;
            index=j;nearest=d;
        }
        require(index>=0,"find a leafy branch");
        auto a=takeWood(index);
        require(Housing::fitsBrush(*a),"brushy fork");
    }
    bool lace(){
        auto& h=w.housing;
        auto& inv=w.survival.inv;
        require(!h.houses.empty(),"shelter frame");
        for(int slot:{3,2,4,1,5}){
            const auto& p=h.houses[0].plan;
            if(p.courses(slot)>=Housing::maxCourses(p.partAt(slot)))continue;
            if(!inv.has(Item::Cord)){collect(Item::Fibre,2);craft(Item::Cord);}
            gatherBrush();gatherBrush();
            eye=buildingView();
            bool ok=h.clad(w,eye,inv,slot);
            require(ok,"lash the boughs "+h.feedback);
            w.step(eye,1./60.);
            return true;
        }
        return false;
    }
    void cladding(){while(lace()){}}
    // Rehearse the identical fixed-step edge sweep used by the hand.
    // This is a camera operator looking for a good physical strike.
    WoodImpact forecast(Eye at)const{
        float s=.0001f;
        for(int j=0;j<36;j++){
            float a=s/Actions::period;
            s+=1.f/120;
            auto impact=w.actions.contactAt(w,at,a,s/Actions::period);
            if(impact.valid())return impact;
        }
        return {};
    }
    static V3 cutSite(const Tree& t){
        auto& l=t.shape.limbs[0];
        return blend(l.a,l.b,saturate((t.base.y+1.28f-l.a.y)/(l.b.y-l.a.y)));
    }
    bool aimBlow(int id,int n){
        const auto& t=w.forest.trees[id];
        if(t.falling()||t.cut.felled)return false;
        V3 site=cutSite(t);
        for(int k=0;k<24;k++){
            int offset=k%2?(k+1)/2:-k/2;
            float angle=pi*.5f+(n%5-2)*.34f+(n/5)*pi+.217f*offset;
            V3 outward=radial(angle);
            V2 p=site.xz+outward.xz*(k<12?(w.scene==2?.881f:.788f):.81f);
            if(simd_distance_squared(w.constrain(p,p),p)>.0004f)continue;
            Eye test{up(p,w.floor(p)+1.58f)};
            test.lookAt(site);
            float pitch=asinf(std::clamp((site.y-test.p.y)/.753f,-.62f,.6f));
            test.pitch=pitch;
            auto hit=forecast(test);
            if(hit.tree!=id||hit.energy<1||wood::selectedLimb(t.shape,hit.face)!=0)continue;
            eye=test;
            return true;
        }
        return false;
    }
    bool aimPost(ArtifactRef a,V3 target,int pass=0){
        auto& h=w.housing;
        float best=0;
        for(float distance:{.79f,.86f,.74f,.65f})for(int trial=0;trial<36;trial++){
            float angle=pi*.5f+(pass%5-2)*.32f+2*pi*trial/36;
            V2 p=target.xz+radial(angle).xz*distance;
            if(simd_distance_squared(w.constrain(p,p),p)>.0004f)continue;
            Eye e{up(p,w.floor(p)+1.58f)};
            e.lookAt(target);
            e.pitch=asinf(std::clamp((target.y-e.p.y)/.753f,-.62f,.6f));
            auto hit=forecast(e);
            if(hit.surface!=Impact::House||hit.energy<1.f)continue;
            auto member=h.memberAt(hit.face);
            if(!member||member->id!=a->id)continue;
            int limb=wood::selectedLimb(a->shape,hit.face-member->first);
            if(limb<0||!HouseFailure::shaft(a->shape,limb))continue;
            float error=simd_distance(hit.point,target);
            float score=hit.energy/(1.f+error*33.f);
            if(score<=best)continue;
            best=score;
            eye=e;
            if(score>8.5f)return true;
        }
        return best>0;
    }
    void chop(){
        require(w.actions.use(w,eye),"swing axe");
        w.actions.releaseUse(w,eye);
        wait(.54f);
    }
    void weaken(int id,int firstPass=0){
        auto& t=w.forest.trees[id];
        for(int trial=0;trial<55&&!t.falling()&&!t.cut.felled;trial++){
            require(aimBlow(id,firstPass+trial),"edge reach");
            chop();
        }
        require(t.falling()||t.cut.felled,"sever trunk");
    }
    void settle(int tree){
        for(int i=0;i<950&&w.forest.trees[tree].falling();i++)w.step(eye,1./60.);
        require(w.forest.trees[tree].cut.felled,"grounded tree");
    }
    int fell(bool footing=false){
        eye=w.camera(0);
        int id=faceTree(footing);
        weaken(id);
        settle(id);
        return id;
    }
    Eye fallenView(int tree,float t=0.f)const{
        const auto& root=w.forest.trees[tree];
        V3 d=root.cut.direction,r=cross(d,Y);
        V3 look=root.pivot()+d*(.38f*root.height);
        look.y=w.ground(look.x,look.z)+.78f;
        float angle=blend(-.74f,.45f,smooth(0,1,t));
        V3 at=look+(-r*cosf(angle)+d*sinf(angle))*(root.height*.796f);
        at.y=std::max(look.y+.88f,w.ground(at.x,at.z)+1.82f)+.91f;
        Eye e{at,0,0,51};
        e.lookAt(look);
        return e;
    }
    int faceTree(bool footing=false){
        equip(Item::Axe);
        int best=-1;
        float distance=INFINITY;
        for(int i=0;i<int(w.forest.trees.size());i++){
            const auto& t=w.forest.trees[i];
            if(t.cut.changed||t.shape.limbs.empty())continue;
            const auto& root=t.shape.limbs[0];
            if(root.role!=TreeRole::Trunk||root.b.y-t.base.y<2.20f)continue;
            auto site=cutSite(t);
            float r=blend(root.r0,root.r1,treeparts::projection(root,site));
            if(r<.092f||r>(footing?.174f:.169f))continue;
            float clearing=simd_distance(t.base.xz,V2{0,8});
            if(footing&&clearing<4.7f)continue;
            if(fabsf(t.base.x)>15.9f||t.base.z<.5f||t.base.z>19.5f)continue;
            // Choose a crown with room to fall. Prefer the far side of
            // the clearing when collecting footings. A fork straddling
            // a second trunk can hold the cut tree upright.
            float d=simd_distance_squared(t.base,eye.p);
            // A footing has to be carried away. Prefer a slimmer trunk
            // when the nearer tree would leave a heavy, tangled crown.
            if(footing)d+=750.f*r;
            if(footing&&clearing<6.7f)d+=1000.f;
            if(d>=distance)continue;
            {
                bool tangled=false;
                for(auto& other:w.forest.trees)if(&other!=&t&&
                    simd_distance_squared(other.base.xz,t.base.xz)<sq(t.height+other.radius)){
                    for(auto& trunk:other.shape.limbs)if(trunk.role==TreeRole::Trunk){
                        TimberNeighbor::Axis a{trunk.a,trunk.b,trunk.r0,trunk.r1};
                        for(auto& l:t.shape.limbs)if(l.role!=TreeRole::Foliage&&l.role!=TreeRole::Root){
                            TimberNeighbor::Axis b{l.a,l.b,l.r0,l.r1};
                            V2 st=TimberNeighbor::closest(a,b);
                            if(simd_distance_squared(a.at(st.x),b.at(st.y))<sq(a.radius(st.x)+b.radius(st.y))){
                                tangled=true;break;
                            }
                        }
                        if(tangled)break;
                    }
                    if(tangled)break;
                }
                if(tangled)continue;
            }
            best=i;distance=d;
        }
        require(best>=0,"upright tree");
        require(aimBlow(best,0),"reach bark");
        return best;
    }
};
}
