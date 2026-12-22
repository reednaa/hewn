#pragma once
#include "HousingArt.hpp"
#include "HousingContact.hpp"
#include "HousingStock.hpp"
#include "HousingFailure.hpp"
#include "Connections.hpp"

namespace sw {

// A foundation owns a local coordinate system. Subsequent parts snap to it,
// so repeated building and refitting never accumulate placement error.
class Housing : public HouseRelease {
    struct Target {
        int house=-1;
        HousePart part=HousePart::Empty;
        int side=0;
    };
    HouseContact contact;
    Mesh doorMesh;
    Target choice;
    HousePlan draft;
    HouseTrade trade;
    int turns=0;
    bool weaving=false,repairing=false;
    int weaveSlot=0;
    HousePart manual=HousePart::Empty;
    struct Nearby {
        bool requested=false, locked=false, blocked=false;
        V2 aim{},eye{},site{};
        float angle=0;
        bool missed=false;
    } nearby;
    static constexpr float r=HousePlan::radius;
    static constexpr float body=HousePlan::bodyRadius;
    static constexpr float turn=pi/12;

    void resetSelection() { manual=HousePart::Empty; turns=weaveSlot=0; weaving=false; nearby={}; }
    static std::string describe(const Cost& list,bool weave=false) {
        std::string s;
        for(auto stack:list) {
            if(!s.empty())s+="  ";
            s+=std::to_string(stack.count)+" ";
            if(weave&&stack.item==Item::Stick)s+=stack.count==1?"leafy bough":"leafy boughs";
            else s+=itemLabel(stack.item,stack.count);
        }
        return s;
    }

    bool inBounds(V2 p) const {
        if(expanded)return WorldSpec::inside(p,.24f);
        return fabsf(p.x)<=17.75f && p.y>=-1.45f && p.y<=21.75f;
    }

    template<class W>
    const char* obstacle(const W& w,const HouseRect& area,int own=-1) const {
        for(const auto& t:w.trunks)if(area.touches(t.p,t.radius))return "Tree or rock in the way";
        if constexpr(requires{w.forest.intersects(area);})
            if(w.forest.intersects(area))return "Move the fallen tree first";
        if constexpr(requires{w.survival.nodes;}) {
            for(const auto& n:w.survival.nodes){
                if(!n.count()||!n.solid()||!area.touches(n.p.xz,n.radius()))continue;
                if(n.item()==Item::Log&&simd_length_squared(n.axis)>.01f) {
                    V2 axis=simd_normalize(n.axis);
                    auto& pole=*n.objects.front();
                    HouseRect bounds{n.p.xz,axis,{-axis.y,axis.x},pole.length*.5f,.5f*pole.diameter+.21f};
                    if(!area.overlaps(bounds))continue;
                }
                return n.tool==Item::Pick?"Mine the outcrop first":"Move the fallen pole first";
            }
        }
        if constexpr(requires{w.storage.baskets;}){
            for(const auto& b:w.storage.baskets)
                if(area.touches(b.p.xz,b.radius))return "Move the basket first";
        }
        for(int i=0;i<int(houses.size());i++) {
            if(i==own)continue;
            auto& plan=houses[i].plan;
            if(area.overlaps(plan.footprint(HousePlan::overhang)))return "Leave space between roofs";
        }
        return nullptr;
    }

    static HouseRect access(const HousePlan& p,int side) {
        return {p.world(0,r-.08f,side),p.right(side),p.front(side),HousePlan::doorHalf+.048f,.573f};
    }

    // A loose item's own pickup point must stay reachable once the posts
    // are driven in. Loose material under the open floor remains accessible.
    template<class W>
    static Item looseAtWall(const W& w,const HousePlan& p,int side) {
        if constexpr(requires{w.survival.nodes;}) {
            HouseRect wall{p.world(0,r,side),p.right(side),p.front(side),r+.112f,.124f};
            for(const auto& n:w.survival.nodes){
                if(!n.count()||validItem(n.tool)||!wall.touches(n.p.xz,.037f))continue;
                if(p.contains(n.p.xz)||n.p.y+n.aimHeight()>p.level-.08f)return n.item();
            }
        }
        return Item::Count;
    }

    template<class W>
    static Item looseAtPost(const W& w,const HousePlan& p) {
        if constexpr(requires{w.survival.nodes;}) {
            for(const auto& n:w.survival.nodes){
                if(!n.count()||validItem(n.tool)||p.footprint().touches(n.p.xz))continue;
                for(int i=0;i<4;i++){
                    if(simd_length_squared(p.post(i)-n.p.xz)<sq(.373f))return n.item();
                }
            }
        }
        return Item::Count;
    }

    template<class W>
    std::string grade(const W& w,const Eye& e,HousePlan& plan,int& side)const {
        float lo=INFINITY, hi=-INFINITY;
        bool inside=true,dry=true;
        auto sample=[&](V2 q) {
            float h=w.ground(q.x,q.y);
            lo=std::min(h,lo); hi=std::max(h,hi);
            if constexpr(requires{w.waterDepth(q);})if(expanded&&w.waterDepth(q)>.025f)dry=false;
            return h;
        };
        for(int i=0;i<4;i++){
            plan.ground[i]=sample(plan.post(i));
            V2 corner=plan.world(r,r,i);
            sample(corner);
            inside &= inBounds(corner);
        }
        // The perimeter dismisses most water and cliff sites. Only the
        // survivors need an interior grid for bumps between the supports.
        if(inside&&(expanded?dry:lo>=.08f)&&hi-lo<=1.7f) {
            for(int j=-6;j<=6;j++)for(int i=-6;i<=6;i++) {
                if(abs(i)==6&&abs(j)==6)continue;
                sample(plan.world(r*i/6,r*j/6));
            }
        }
        plan.level=sample(plan.center);
        if(!inside)return "Choose a site inside the valley";
        if(expanded?!dry:lo<.08f)return "Choose dry ground";
        if(hi-lo>1.7f)return "Find a gentler slope";
        for(int i=0;i<4;i++)
            if(fabsf(plan.ground[i]-plan.ground[(i+1)&3])>1.15f)return "Find a gentler slope";
        if(plan.contains(e.p.xz,body))return "Step clear of the footings";
        if(auto reason=obstacle(w,plan.footprint(HousePlan::overhang)))return reason;
        if(auto item=looseAtPost(w,plan);validItem(item))
            return std::string("Gather ")+itemName(item)+" by the post";
        int door=entrance(w,plan,-1,e.p.xz,true);
        if(door<0)return "Allow room for a gate";
        side=door;
        if constexpr(requires{w.home;})if(survey){
            for(int k=0;k<4;k++)if(validItem(looseAtWall(w,plan,k)))
                return "Gather loose materials along the walls";
            return w.home.checkSite(w,e,plan,door);
        }
        return {};
    }

    // Search only on an explicit Q press. Keep candidates in view and
    // within editing reach, and reject blocked sites before sampling soil.
    template<class W>
    bool seek(const W& w,const Eye& e,V2 aim,float angle) {
        V2 forward{sinf(e.yaw),-cosf(e.yaw)};
        float best=INFINITY;
        constexpr float stride=.25f;
        for(int ring=0;ring<=9 && sq(ring*stride)<best;ring++) {
            for(int j=-ring;j<=ring;j++)for(int i=-ring;i<=ring;i++){
                if(std::max(abs(i),abs(j))!=ring)continue;
                V2 shift{stride*i,stride*j};
                V2 at=aim+shift;
                float depth=simd_dot(at-e.p.xz,forward);
                float side=simd_dot(at-e.p.xz,e.right().xz);
                if(!inBounds(at)||depth<2.46f||depth>5.14f||fabsf(side)>1.85f)continue;
                for(int offset:{0,1,-1,2,-2}) {
                    if(offset&&turns)continue;
                    float score=simd_length_squared(shift)+sq(offset*.373f);
                    if(score>=best)continue;
                    HousePlan trial;
                    trial.center=at;
                    trial.angle=angle+offset*turn;
                    if(obstacle(w,trial.footprint(HousePlan::overhang)))continue;
                    int door=0;
                    if(!grade(w,e,trial,door).empty())continue;
                    for(int side=0;side<4;side++)if(validItem(looseAtWall(w,trial,side))){
                        score+=1.f;
                        break;
                    }
                    if(score>=best)continue;
                    draft=trial;
                    choice.side=door;
                    best=score;
                }
            }
        }
        if(!std::isfinite(best))return false;
        nearby={false,true,false,aim,e.p.xz,draft.center,draft.angle};
        return true;
    }

    template<class W>
    std::string foundation(const W& w,const Eye& e) {
        V2 heading{sinf(e.yaw),-cosf(e.yaw)};
        float distance=std::clamp(3.5f+(e.pitch+.36f)*2.5f,2.53f,4.5f);
        V2 aim=e.p.xz+heading*distance;
        // Fine adjustments follow the view smoothly. Moving the reticle
        // deliberately releases a site that was found with Q.
        if(simd_length_squared(aim-nearby.aim)>sq(.368f)||
           simd_length_squared(e.p.xz-nearby.eye)>sq(.27f)){
            nearby.locked=false;
            nearby.missed=false;
        }
        float angle=e.yaw+((turns+3)%6-3)*turn;
        draft={};
        draft.center=nearby.locked?nearby.site:aim;
        draft.angle=nearby.locked?nearby.angle:angle;
        auto reason=grade(w,e,draft,choice.side);
        if(nearby.requested&&!reason.empty()){
            if(seek(w,e,aim,angle))reason.clear();
            else {
                nearby.aim=aim;
                nearby.eye=e.p.xz;
                nearby.missed=true;
            }
        }
        nearby.requested=false;
        nearby.blocked=!reason.empty();
        if(nearby.missed&&nearby.blocked)reason="Move closer to open ground";
        return reason;
    }

    template<class W>
    std::string landing(const W& w,const HousePlan& p,int house,int side)const {
        for(float x : {-.315f,0.f,.315f}){
            float previous=0;
            for(int i=-2;i<=3;i++){
                V2 q=p.world(x,r+.225f*i,side);
                float h=w.ground(q.x,q.y);
                bool wet=h<.08f;
                if constexpr(requires{w.waterDepth(q);})if(expanded)wet=w.waterDepth(q)>.025f;
                if(!inBounds(q)||wet||(i>-2&&fabsf(previous-h)>.35f))
                    return "Gate too steep. R picks another side";
                previous=h;
            }
        }
        if(auto reason=obstacle(w,access(p,side),house))return reason;
        return {};
    }
    template<class W>
    int entrance(const W& w,const HousePlan& p,int house,V2 eye,bool avoidPlayer)const {
        int first=p.nearestSide(eye),best=-1;
        float distance=INFINITY;
        for(int k=0;k<4;k++){
            int side=(first+k)&3;
            if(p.panels[side]!=HousePart::Empty||!landing(w,p,house,side).empty())continue;
            if(avoidPlayer&&access(p,side).touches(eye,body))continue;
            if(!k)return first;
            float d=simd_length_squared(p.world(0,r,side)-eye);
            if(d<distance){best=side;distance=d;}
        }
        return best;
    }

    template<class W>
    static void lock(W& w,House& h) {
        for(int i=0;i<4;i++){
            V2 q=h.plan.post(i);
            w.bed.nearby(q,.235f,[&](int id,auto& cell) {
                if(!cell.fixed&&simd_length_squared(cell.site-q)<sq(.235f)){
                    cell.fixed=true;
                    h.footing.push_back(id);
                }
            });
        }
    }
    template<class W>
    static void release(W& w,const House& h) {
        for(int id:h.footing)w.bed.cells[id].fixed=false;
    }

    int focus(Eye e) const {
        V2 n{sinf(e.yaw),-cosf(e.yaw)};
        float best=INFINITY;
        int id=-1;
        for(int k=0;k<int(houses.size());k++){
            auto& p=houses[k].plan;
            if(p.contains(e.p.xz))return k;
            V2 d=p.center-e.p.xz;
            float depth=simd_dot(n,d);
            float side=fabsf(simd_dot(d,e.right().xz));
            if(depth<0||depth>5.37f||side>r+.435f)continue;
            float score=depth+side*1.4f;
            if(score<best){best=score;id=k;}
        }
        return id;
    }

    // Aim at a panel as a whole, even through an open doorway or window.
    // Arrow collision below instead uses the exact triangles around each gap.
    Target aim(Eye e,int id)const {
        const HousePlan& p=houses[id].plan;
        V3 v=e.forward();
        float best=7.65f;
        Target t{id,HousePart::Empty,p.nearestSide(e.p.xz)};
        for(int i=0;i<4;i++){
            if(p.panels[i]==HousePart::Empty)continue;
            float speed=simd_dot(v.xz,p.front(i));
            if(fabsf(speed)<.0001f)continue;
            float time=(r-p.local(e.p.xz,i).y)/speed;
            if(time<0||time>=best)continue;
            V3 hit=e.p+v*time;
            float sill=p.grade(hit.xz);
            if(fabsf(p.local(hit.xz,i).x)>r+.114f||hit.y<sill||hit.y>sill+HousePlan::eave)continue;
            best=time;
            t={id,p.panels[i],i};
        }
        if(v.y<-.0001f){
            float time=(p.level-e.p.y)/v.y;
            if(time>=0&&time<best&&p.contains((e.p+v*time).xz,.045f)){
                best=time;
                t={id,HousePart::Deck,0};
            }
        }
        if(p.roof){
            V2 local=p.local(e.p.xz,p.gable);
            float speed=simd_dot(v.xz,p.right(p.gable));
            float ridge=houseArt::pitched(p,houseArt::roofSide(p))?houseArt::ridge:2.41f;
            float slope=(houseArt::skirt-ridge)/houseArt::reach;
            for(float s : {-1.f,1.f}){
                float dy=v.y-slope*speed*s;
                if(fabsf(dy)<.0001f)continue;
                float time=(p.level+ridge+.047f+local.x*s*slope-e.p.y)/dy;
                if(time<=0||time>=best)continue;
                V2 q=p.local((e.p+v*time).xz,p.gable);
                if(fabsf(q.y)>houseArt::reach+.11f||q.x*s<0||q.x*s>houseArt::reach+.115f)continue;
                best=time;
                t={id,HousePart::Roof,p.gable};
            }
            if(t.part==HousePart::Empty&&v.y>.12f)t={id,HousePart::Roof,p.gable};
        }
        return t;
    }

    static int firstDoor(const HousePlan& p) {
        for(int i=0;i<4;i++)if(p.panels[i]==HousePart::Door)return i;
        return 0;
    }
    template<class W>
    std::string choose(const W& w,const Eye& e,int id) {
        weaving=repairing=false;
        if(id<0||manual==HousePart::Deck){
            choice={-1,HousePart::Deck,0};
            return foundation(w,e);
        }
        nearby={};
        const HousePlan& p=houses[id].plan;
        draft=p;
        auto lace=[&]()->std::string{
            int slot=HousePlan::index(choice.part,choice.side);
            if(p.courses(slot)>=houseLimit(choice.part))return "Full   X unlace   Q change part";
            weaving=true;
            return {};
        };
        if(p.lost[0]){
            choice={id,HousePart::Deck,0};
            repairing=true;
            return weaveSlot?"Repair the footings first":"";
        }
        if(weaveSlot){
            choice={id,p.partAt(weaveSlot),weaveSlot==5?p.gable:weaveSlot-1};
            return lace();
        }
        auto target=aim(e,id);
        int side=p.nearestSide(e.p.xz);
        if(manual==HousePart::Empty&&!turns){
            int hit=HousePlan::index(target.part,target.side);
            if(p.lost[hit]){
                choice=target;
                repairing=true;
                return {};
            }
        }
        if(p.panelCount()<4){
            if(!p.hasDoor()) {
                int door=entrance(w,p,id,e.p.xz,true);
                if(door>=0)side=door;
            }
            for(int i=0;i<4 && p.panels[side]!=HousePart::Empty;i++)side=(side+1)&3;
        } else if(target.part!=HousePart::Empty&&target.part!=HousePart::Deck&&target.part!=HousePart::Roof){
            side=target.side;
        }
        HousePart part=manual;
        if(part==HousePart::Empty) {
            if(p.panelCount()==4) {
                if(!p.roof||target.part==HousePart::Roof)part=HousePart::Roof;
                else part=p.panels[(side+turns)&3];
            } else if(!p.hasDoor())part=HousePart::Door;
            else part=((side+turns)&3)==((firstDoor(p)+2)&3) ? HousePart::Wall : HousePart::Window;
        }
        if(part==HousePart::Roof) {
            draft.gable=((p.roof?p.gable:firstDoor(p))+turns)&1;
            choice={id,part,draft.gable};

            draft.roof=true;
            if(!p.supportsRoof())return "Fit two opposite walls first";
            if(p.roof&&p.lost[5]){repairing=true;draft.gable=p.gable;choice.side=p.gable;return {};}
            if(p.roof&&draft.gable==p.gable)return lace();
            return {};
        }

        side=(side+turns)&3;
        choice={id,part,side};
        if(part==p.panels[side]){
            if(p.lost[side+1]){repairing=true;return {};}
            return lace();
        }
        return panel(w,e,id,part,side);
    }
    template<class W>
    std::string panel(const W& w,Eye e,int id,HousePart part,int side){
        const auto& p=houses[id].plan;
        choice={id,part,side};
        if(p.panels[side]==part)return "Already fitted";
        if(p.courses(side+1))return "X unlace the boughs before refitting";
        draft.lost[side+1]=0;
        draft.panels[side]=part;
        draft.open[side]=false;
        if(draft.panelCount()==4&&!draft.hasDoor())return "Leave a doorway for access";
        if(!draft.hasDoor()&&entrance(w,draft,id,e.p.xz,false)<0)
            return "Keep this side for the entrance";
        if(part==HousePart::Door){
            auto reason=landing(w,draft,id,side);
            if(!reason.empty())return reason;
        }
        if(auto item=looseAtWall(w,draft,side);validItem(item))
            return std::string("Gather nearby ")+itemName(item)+" first";
        return {};
    }

    Target findDoor(Eye e)const {
        Target found;
        float best=INFINITY;
        V2 direction=e.forward().xz;
        for(int id=0;id<int(houses.size());id++){
            auto& p=houses[id].plan;
            for(int i=0;i<4;i++)if(p.gate(i)){
                V2 q=p.local(e.p.xz,i);
                V2 d=p.world(0,r,i)-e.p.xz;
                float dist=simd_length(d);
                if(fabsf(q.x)>1.34f||dist>2.62f||fabsf(e.p.y-p.level-1.1f)>2.14f)continue;
                // Looking at a basket, a dropped item or a rear window must
                // not operate a door behind the player.
                float forward=simd_dot(d,direction);
                if(dist>.15f&&(forward<dist*.5f||fabsf(simd_dot(d,e.right().xz))>.91f))continue;
                float score=dist-.425f*forward;
                if(score<best){found={id,HousePart::Door,i};best=score;}
            }
        }
        return found;
    }

    void rebuild(){
        contact.clear();
        members.clear();
        solids.v.clear();
        solids.limbs.clear();
        for(int id=0;id<int(houses.size());id++){
            const HousePlan& p=houses[id].plan;
            auto emit=[&](HousePart part,int side,auto draw) {
                size_t start=solids.v.size();
                draw(houseArt::Assembly(solids,&members,id,HousePlan::index(part,side)));
                contact.add(solids,start,id,part,side);
            };
            emit(HousePart::Deck,0,[&](auto mesh){houseArt::deck(mesh,p);});
            for(int i=0;i<4;i++)emit(p.panels[i],i,[&](auto mesh){houseArt::panel(mesh,p,i);});
            if(p.roof)emit(HousePart::Roof,p.gable,[&](auto mesh){houseArt::roof(mesh,p);});
        }
        for(size_t i=0;i<structure.nodes.size();i++){
            auto& j=structure.nodes[i];
            size_t start=solids.v.size();
            auto f=work::opened(j);
            houseArt::Assembly(solids,&members,-1,int(i)).put(*j.member,f);
            if(j.cord){
                int parent=structure.index(j.parent);
                auto& base=*structure.nodes[parent].member;
                workshop::binding(solids,*j.cord,shaping::along(j.pin,Y),work::wrapRadius(base,*j.member),.068f);
                members.back().end=int(solids.v.size());
            }
            contact.add(solids,start,-1,HousePart::Deck,int(i));
        }
        ++revision;
    }

    static bool blocksPlayer(const Mesh& mesh,HousePart part,V2 at,float altitude) {
        HouseContact candidate;
        candidate.add(mesh,0,0,part,0);
        return candidate.blocked(mesh,0,at,altitude);
    }
    bool fail(std::string why) {
        feedback=std::move(why);
        return false;
    }

public:
    bool expanded=false;
    work::Structure structure;
    bool freeBuild=false,hinged=false,survey=false;
    enum Fit {Rest,Embed,Join};
    Fit fit=Rest;
    bool assist=true;
    int choiceIndex=0;
    uint64_t selectedMember=0;
    void nextFit(){
        fit=Fit((int(fit)+1)%3);hinged=false;
    }
    V3 tilt{};
    float reach=1.8f;
    work::Joint candidate;
    template<class W>void settleFrame(W& w){
        auto failed=structure.unstable(w);
        bool changed=!failed.empty();
        while(!failed.empty()){
            for(auto it=failed.rbegin();it!=failed.rend();++it){
                auto& j=structure.nodes[*it];
                auto f=work::opened(j);
                if(j.member->shape.treeId){
                    auto& b=w.forest.wood.emplace_back();
                    b.id=j.member->id;b.record=j.member;b.shape=j.member->shape;b.pose=f;
                    if(!b.wake())b.resting=true;
                }else toss(j.member,f,{},{});
                if(j.cord)toss(j.cord,shaping::along(j.pin,Y),{},{});
                structure.nodes.erase(structure.nodes.begin()+*it);
            }
            failed=structure.unstable(w);
        }
        if(changed){
            w.forest.rebuild();feedback="Support lost / members released";
        }
        ++footprintRevision;rebuild();
    }
    template<class W>std::string inspectSeat(const W& w,Eye e,work::Joint& j,const Inventory& inv)const{
        if(!j.member||structure.nodes.size()>=4096)return "Choose an available member";
        if(!w.bed.contains(j.pose.origin.xz)||simd_distance(e.p,j.pose.origin)>3.4f)return "Move closer to the site";
        if(j.member->item==Item::Cord||j.member->item==Item::Fibre)return "Bind or weave loose strands first";
        if(!j.hinge&&j.member->length<.02f)return "Choose a larger support";
        if(expanded){
            for(auto& v:j.member->shape.v)
                if(!w.bed.contains(j.pose.point(shaping::xyz(v)).xz))return "Bring the ends inside the valley";
            float gap=structure.clearance(w,j,&j.pin);
            if(fit!=Embed&&gap<-.008f)return "Lift the member clear of the soil";
            if(fit==Embed){
                if(j.member->length<.17f||fabsf(j.pose.y.y)<.63f)return "Stand a longer member upright";
                if(gap>-.035f||gap<-.36f)return "Sink one end into the soil";
                int k=w.bed.at(j.pin.xz);
                if(k<0||w.bed.cells[k].fixed)return "Choose movable soil";
                auto& c=w.bed.cells[k];
                if(c.metres(c.volume())< -gap)return "Reached the base of the soil";
                float grip=1.f-.54f*c.moisture;
                j.capacity=grip*1.35e6f*sq(j.member->diameter)*std::min(1.f,-gap/.19f);
                if(j.capacity<=0)return "No bearing surface";
            }
        }
        if(!expanded||fit==Join){
            auto issue=structure.seat(w,j,inv,expanded);
            if(!issue.empty())return issue;
        }
        Mesh m;
        shaping::rigid(m,j.member->shape,j.pose);
        if(blocksPlayer(m,HousePart::Wall,e.p.xz,w.ground(e.p.x,e.p.z)))return "Step clear of the member";
        V3 block;
        if(w.rockIndex.trace(w.props,e.p,j.pose.origin,block)||w.forest.index.trace(w.forest.standing,e.p,j.pose.origin,block))
            return "Reach is obstructed";
        if(expanded){
            if(trace(e.p,j.pose.origin,block)&&simd_distance(block,j.pose.origin)>.035f)return "Reach is obstructed";
            // Test inset triangle edges so touching faces remain legal.
            auto edge=[&](V3 a,V3 b){
                V3 p=blend(a,b,.08f),q=blend(b,a,.08f);
                return trace(p,q,block)||w.rockIndex.trace(w.props,p,q,block)||w.forest.index.trace(w.forest.standing,p,q,block);
            };
            for(size_t i=0;i<m.v.size();i+=3){
                V3 a=shaping::xyz(m.v[i]),b=shaping::xyz(m.v[i+1]),c=shaping::xyz(m.v[i+2]);
                if(edge(a,b)||edge(b,c)||edge(c,a))return "Overlaps solid material";
            }
        }
        return {};
    }
    template<class W>void displace(W& w,const work::Joint& j){
        const float radius=std::clamp(j.member->diameter*.5f,.004f,.24f);
        auto& bed=w.bed;
        auto site=j.pin.xz;
        std::vector<int> ring;
        bed.nearby(site,radius+.13f,[&](int id,const Column& c){
            if(simd_distance(site,c.site)>radius+.045f&&!c.fixed)ring.push_back(id);
        });
        if(ring.empty())return;
        Mix soil;
        int foot=bed.at(site);
        bed.nearby(site,radius+.07f,[&](int id,Column& c){
            float d=simd_distance(site,c.site);
            if(d>radius&&id!=foot)return;
            float fraction=std::min(1.f,pi*sq(radius)/c.area);
            soil+=c.extract(c.units(std::max(0.f,c.elevation()-j.pin.y)*fraction));
            bed.touch(id);
        });
        for(size_t k=0;k<ring.size();k++)bed.deposit(ring[k],soil.take(soil.volume()/(ring.size()-k)));
    }
    template<class W>bool install(W& w,Eye e,work::Joint j,Inventory& inv){
        auto why=inspectSeat(w,e,j,inv);
        if(!why.empty())return fail(why);
        auto next=inv;
        ArtifactRef taken;
        if(!next.takeId(j.member->id,taken)||taken!=j.member)return fail("Member unavailable");
        if(j.cord&&(!next.takeId(j.cord->id,taken)||taken!=j.cord))return fail("Cord unavailable");
        inv=std::move(next);selectedMember=0;
        if(expanded&&fit==Rest){
            if(j.member->shape.treeId&&!j.member->shape.limbs.empty()){
                auto& b=w.forest.wood.emplace_back();
                b.id=j.member->id;b.record=j.member;b.shape=j.member->shape;b.pose=j.pose;
                if(!b.wake())b.resting=true;
                w.forest.rebuild();
            }else toss(j.member,j.pose,{},{});
            feedback="Released";return true;
        }
        if(expanded&&fit==Embed){displace(w,j);w.bed.updateMeshes();}
        structure.nodes.push_back(j);
        feedback=j.hinge?"Hinge fitted":"Member placed";
        settleFrame(w);
        return structure.index(j.member->id)>=0;
    }
    template<class W>void freePreview(const W& w,Eye e,const Inventory& inv){
        Stock options=inv.stock();
        if(inv.hauled())options.insert(options.begin(),inv.hauled());
        candidate={};valid=false;title=hinged?"Hinged member":"Free placement";
        hint="Gather a piece or haul timber";cost="";previewColor=0xff997a;
        if(options.empty())return;
        if(selectedMember)for(size_t i=0;i<options.size();i++)if(options[i]->id==selectedMember)choiceIndex=int(i);
        candidate.member=options[choiceIndex%options.size()];
        selectedMember=candidate.member->id;
        candidate.hinge=hinged&&(!expanded||fit==Join);
        candidate.pose=work::rotation(tilt,e.p+e.forward()*reach);
        if(expanded){
            title=std::string(fit==Rest?"Rest":fit==Embed?"Embed":hinged?"Hinge":"Join")+
                (assist?"   ·   F change":"   ·   Free aim");
            auto& pose=candidate.pose;
            if(assist){
                V3 target{},hit{};
                bool land=w.bed.hit(e.p,e.forward(),target,3.14f);
                V3 limit=land?target:e.p+e.forward()*3.14f;
                bool onFrame=trace(e.p,limit,hit);
                if(onFrame)limit=hit;
                bool onRock=w.rockIndex.trace(w.props,e.p,limit,hit);
                if(onRock)limit=hit;
                if(onRock||onFrame){
                    // Move the closest point on the actual member to the surface.
                    pose.origin=limit-e.forward()*(.5f*candidate.member->diameter+.002f);
                    auto p=work::nearest(*candidate.member,shaping::inversePoint(pose,limit));
                    pose.origin+=limit-pose.point(p)-e.forward()*.0015f;
                }else if(land){
                    pose.origin=target;
                    float depth=fit==Embed?std::clamp(candidate.member->length*.18f,.045f,.28f):-.002f;
                    pose.origin.y-=structure.clearance(w,candidate)+depth;
                }
            }
        }
        auto why=inspectSeat(w,e,candidate,inv);
        valid=why.empty();previewColor=valid?0x84ffd3:0xff997a;
        hint=valid?(expanded?"Click place   /   R T Y turn   /   Shift fine":"Click to place / H hinge / wheel depth"):why;
        cost=std::string(itemName(candidate.member->item))+"   "+std::to_string(candidate.member->grams)+" g"+(candidate.cord?" + cord":"");
        shaping::rigid(preview,candidate.member->shape,candidate.pose);
        for(auto& v:preview.v)v.albedo=previewColor;
    }
    template<class W>bool salvage(W& w,Eye e,Inventory& inv){
        int i=structure.aim(e);
        if(i<0)return fail("Aim at a member");
        auto& j=structure.nodes[i];
        Stock parts{j.member};if(j.cord)parts.push_back(j.cord);
        if(!reclaimHouseStock(inv,parts))return fail("Make room for the pieces");
        structure.nodes.erase(structure.nodes.begin()+i);
        feedback="Member recovered";
        settleFrame(w);return true;
    }
    void restoreFrame(){rebuild();++footprintRevision;}
    Mesh solids,preview;
    std::vector<houseArt::Member> members;
    std::vector<House> houses;
    int revision=0, footprintRevision=0;
    bool active=false,valid=false;
    C previewColor=0x84ffd3;
    std::string title,cost,hint,feedback;

    const houseArt::Member* memberAt(int face)const {
        if(face<0||face%3||face>=int(solids.v.size()))return nullptr;
        auto it=std::lower_bound(members.begin(),members.end(),face,
            [](const auto& m,int k){return m.end<=k;});
        return it==members.end()||face<it->first?nullptr:&*it;
    }
    template<class W>
    bool impact(W& w,const WoodImpact& hit){
        feedback.clear();
        auto* m=memberAt(hit.face);
        if(!m||hit.surface!=Impact::House||!(hit.energy>0)||!std::isfinite(hit.energy)||
            !std::isfinite(hit.momentum)||hit.momentum<0||!treeparts::finite(hit.normal)||
            !treeparts::finite(hit.point)||!treeparts::finite(hit.motion)||
            simd_length_squared(hit.motion)<.00001f)return false;
        if(m->house<0){
            auto& j=structure.nodes.at(m->slot);
            float radius=std::max(.01f,j.member->diameter);
            j.damage+=hit.energy*(1+simd_distance(j.pin,hit.point)/radius)/radius;
            feedback="Joint strained";settleFrame(w);return true;
        }
        auto& house=houses[m->house];
        HouseFailure damage{*this,w.forest,house.plan,solids,members,*m,hit,feedback};
        if(!damage.run())return false;
        if(house.plan.stock[0].empty()){
            release(w,house);
            houses.erase(houses.begin()+m->house);
        }
        if(damage.released)++footprintRevision;
        resetSelection();
        draft={};trade={};
        choice={};valid=false;
        preview.v.clear();
        rebuild();
        return true;
    }
    HousePart selected() const {return choice.part;}
    int selectedSide() const {return choice.side;}
    int selectedHouse() const {return choice.house;}
    const HousePlan& proposed() const {return draft;}

    static bool fitsLog(HousePart part,const Artifact& log){return sw::fitsLog(part,log);}
    static bool fitsBrush(const Artifact& a){return sw::fitsBrush(a);}
    static int maxCourses(HousePart part){return houseLimit(part);}
    static int courses(const HousePlan& p,int slot){return p.courses(slot);}
    bool cladding()const{return weaving;}
    Cost supplyNeeded() const {return trade.missing;}
    V3 gateTarget(int house=0,int side=0) const {
        if(house<0||house>=int(houses.size())||side<0||side>3)return {};
        const auto& p=houses[house].plan;
        if(!p.gate(side))return {};
        return houseArt::gateTarget(p,side);
    }
    float cover(V2 p)const {
        float top=contact.top(solids,p,HousePart::Roof,-INFINITY,INFINITY);
        if(!std::isfinite(top))return top;
        // Feet of pitched braces are real timber, but cannot keep rain
        // off a standing player. Test the actual crown above the head.
        for(const auto& h:houses)
            if(h.plan.roof&&h.plan.contains(p,HousePlan::overhang)&&top>h.plan.grade(p)+1.73f)return top;
        return -INFINITY;
    }

    // Save plans alongside the terrain and inventory. Footing IDs, draw
    // buffers, preview, and interaction state are deliberately transient.
    std::vector<HousePlan> plans() const {
        std::vector<HousePlan> result;
        result.reserve(houses.size());
        for(const auto& h:houses)result.push_back(h.plan);
        return result;
    }
    template<class W>
    bool restore(W& w,const std::vector<HousePlan>& saved) {
        Stock used;
        for(size_t i=0;i<saved.size();i++){
            const HousePlan& p=saved[i];
            if(!inBounds(p.center)||!std::isfinite(p.angle)||!std::isfinite(p.level)
                ||p.level<(expanded?-64.f:.08f)||p.level>(expanded?170.f:64.f)||p.gable<0||p.gable>1
                ||(p.roof&&!p.supportsRoof())||(p.panelCount()==4&&!p.hasDoor()))return false;
            for(int s=0;s<4;s++){
                HousePart a=p.panels[s];
                if(a!=HousePart::Empty&&a!=HousePart::Wall&&a!=HousePart::Window&&a!=HousePart::Door)return false;
                if(!inBounds(p.world(r,r,s))||!std::isfinite(p.ground[s])||p.ground[s]<(expanded?-64.f:.08f)
                    ||fabsf(p.ground[s]-p.level)>1.7f||fabsf(p.ground[s]-p.ground[(s+1)&3])>1.15f)return false;
                if(a!=HousePart::Door&&p.open[s])return false;
            }
            if(!validateHouseStock(p,used))return false;
            for(size_t k=0;k<i;k++){
                const HousePlan& b=saved[k];
                if(p.footprint(HousePlan::overhang).overlaps(b.footprint(HousePlan::overhang)))return false;
            }
        }
        for(const auto& h:houses)release(w,h);
        houses.clear();

        for(const auto& p:saved){
            houses.push_back(House{p,{}});
            lock(w,houses.back());
        }
        active=survey=false;
        resetSelection();
        draft={};trade={};
        preview.v.clear();
        valid=false; choice={};
        title.clear(); cost.clear(); hint.clear(); feedback.clear();
        ++footprintRevision;
        rebuild();
        return true;
    }

    void toggle(){
        active=!active;survey=false;if(!active)freeBuild=false;
        resetSelection();
        draft={};trade={};
        choice={};
        preview.v.clear();
        valid=false;
        title.clear(); cost.clear(); hint.clear(); feedback.clear();
    }
    void cycle(){
        if(freeBuild){++choiceIndex;selectedMember=0;return;}
        if(!active)return;
        if(choice.part==HousePart::Deck) {
            nearby.requested=nearby.blocked;
            return;
        }
        HousePart current=manual==HousePart::Empty?choice.part:manual;
        switch(current){
            case HousePart::Door: manual=HousePart::Window;break;
            case HousePart::Window: manual=HousePart::Wall;break;
            case HousePart::Wall: manual=HousePart::Roof;break;
            case HousePart::Roof: manual=HousePart::Door;break;
            default: manual=HousePart::Empty;break;
        }
    }
    void rotate(){
        if(freeBuild){tilt.y+=pi/12;return;}
        if(!active)return;
        turns=(turns+1)%12;
        nearby.missed=false;
        if(nearby.locked)nearby.angle+=turn;
    }

    template<class W>
    void update(const W& w,Eye e,const Inventory& inv) {
        preview.v.clear();
        if(!active){valid=false;return;}
        if constexpr(requires{w.rockIndex;w.forest.index;})if(freeBuild){freePreview(w,e,inv);return;}
        if constexpr(requires{w.home;})if(survey){
            choice={-1,HousePart::Deck,0};
            auto issue=foundation(w,e);
            if(issue.empty())issue=w.home.shortage(inv);
            valid=issue.empty();
            title="Choose a homesite";
            cost="Wind spindle    3 sticks + 4 flax";
            hint=valid?"Click to stake the site and load up to 4 flax":issue;
            previewColor=valid?0x84ffd3:0xff997a;
            houseArt::outline(preview,draft,choice.part,choice.side,previewColor);
            w.home.mark(preview,draft,choice.side,previewColor);
            return;
        }
        std::string issue=choose(w,e,focus(e));
        const int slot=HousePlan::index(choice.part,choice.side);
        bool keep=!repairing&&!weaving&&choice.house>=0&&houses[choice.house].plan.courses(slot);
        auto yard=weaving||keep?Stock{}:houseYard(w,draft.center);
        if(repairing)trade.repair(draft,slot,inv,yard);
        else trade.plan(choice.part,draft.stock[slot],inv,yard,weaving,keep);
        if(trade.missing.empty())draft.stock[slot]=trade.fitted;
        title=weaving?weaveName(choice.part):houseName(choice.part);
        if(repairing)title="Repair "+title;
        if(choice.part!=HousePart::Deck&&choice.part!=HousePart::Roof){
            V2 normal=draft.front(choice.side);
            float right=simd_dot(normal,e.right().xz);
            bool far=simd_dot(normal,e.forward().xz)>0;
            bool inside=draft.footprint().touches(e.p.xz);
            title+="   /   ";
            if(fabsf(right)>.7071f)title+=right>0?"Right":"Left";
            else if(inside)title+=far?"Ahead":"Behind";
            else title+=far?"Far side":"Near side";
        }
        cost=describe(trade.pay,weaving);
        if(cost.empty())cost="Reuse fitted materials";
        if(weaving)cost+="    "+std::to_string(houses[choice.house].plan.courses(slot)+1)+
                         " / "+std::to_string(houseLimit(choice.part));
        if(!trade.staged.empty())cost+="   ("+std::to_string(trade.staged.size())+" staged)";
        if(!trade.back.empty())cost+="  +"+describe(trade.back)+" back";
        bool ready=issue.empty();
        bool fitted=false;
        if(!ready&&choice.house>=0){
            const auto& p=houses[choice.house].plan;
            fitted=choice.part==HousePart::Roof?p.roof&&draft.gable==p.gable:p.panels[choice.side]==choice.part;
            if(fitted)cost=p.courses(slot)?"X returns "+describe(brushCost(),true):
                                                  "X returns "+describe(houseCost(choice.part));
        }
        if(ready&&!trade.missing.empty()){
            issue="Need "+describe(trade.missing,weaving);
            if(weaving){
                auto first=trade.missing.front();
                if(first.item==Item::Stick)issue="Lift "+describe({first},true)+" near the trees";
                else issue="Twist two flax stems into cord";
            }
            for(auto s:trade.missing)if(s.item==Item::Log&&inv.has(Item::Log))
                for(auto& pole:inv.of(Item::Log))if(!fitsLog(choice.part,*pole)){
                    issue+=choice.part==HousePart::Deck?"   Shorten or move timber":"   Use long slim poles";
                    break;
                }
        }
        if(issue.empty()&&trade.tooHeavy)issue="Make room for returned materials";
        valid=issue.empty();
        if(!valid){
            hint=std::move(issue);
            if(nearby.blocked)hint+="   Q find site";
        }
        else if(weaving){
            size_t i=trade.fitted.size()-3;
            const auto& a=trade.fitted[i];
            const auto& b=trade.fitted[i+1];
            int grams=a->grams+b->grams+trade.fitted.back()->grams;
            hint=std::to_string(int(lroundf(a->length*100)))+" cm + "+
                 std::to_string(int(lroundf(b->length*100)))+" cm    "+std::to_string(grams)+" g";
        }
        else if(choice.part==HousePart::Deck)hint=nearby.locked?"Nearby site   R turn site":"R turn site";
        else if(choice.part==HousePart::Roof)hint="R turn roof   Q change part";
        else hint="Q change part   R next side";
        previewColor=valid?0x84ffd3:fitted?0x83ceff:ready?0xffbf4b:0xff6857;
        if(weaving)houseArt::laceGuide(preview,draft,choice.part,choice.side,
                                      houses[choice.house].plan.courses(slot),previewColor);
        else houseArt::outline(preview,draft,choice.part,choice.side,previewColor);
    }

    template<class W>
    bool place(W& w,Eye e,Inventory& inv) {
        if(!active)return false;
        if constexpr(requires{w.rockIndex;w.forest.index;})if(freeBuild){
            freePreview(w,e,inv);if(!valid)return fail(hint);
            return install(w,e,candidate,inv);
        }
        // Re-evaluate on the input edge. A rendered preview may be older than
        // the latest movement, harvest, or terrain edit.
        update(w,e,inv);
        if(!valid)return fail(hint);
        if constexpr(requires{w.home;})if(survey){
            if(!w.home.stake(w,draft,choice.side))return fail("Gather 3 sticks and 4 flax");
            toggle();
            feedback="Site marked. Bring poles and stones here with N.";
            return true;
        }
        return commit(w,e,inv,false);
    }

    // The site owns deliveries across trips. Recheck the actual terrain,
    // access and occupied sockets before transferring any of those pieces.
    template<class W>
    bool fitDelivery(W& w,Eye e,const HousePlan& site,int id,HousePart part,int side,Stock& supplies){
        if(active||part==HousePart::Empty)return false;
        choice={id,part,side};
        weaving=repairing=false;
        draft=id<0?site:houses.at(id).plan;
        int slot=HousePlan::index(part,side);
        if(id<0){
            int door=side;
            if(auto why=grade(w,e,draft,door);!why.empty())return fail(why);
        }else if(draft.lost[slot]){
            repairing=true;
        }else if(part==HousePart::Roof){
            if(!draft.supportsRoof())return fail("Fit two opposite walls first");
            draft.roof=true;draft.gable=side&1;
        }else if(auto why=panel(w,e,id,part,side);!why.empty())return fail(why);
        if(repairing)trade.repair(draft,slot,{},supplies);
        else trade.plan(part,{}, {},supplies);
        if(!trade.missing.empty())return fail("Need "+describe(trade.missing));
        draft.stock[slot]=trade.fitted;
        if(!commit(w,e,w.survival.inv,true))return false;
        std::erase_if(supplies,[&](auto& a){
            return std::find(trade.staged.begin(),trade.staged.end(),a)!=trade.staged.end();
        });
        return true;
    }
private:
    template<class W>
    bool commit(W& w,Eye e,Inventory& inv,bool delivered){
        if(simd_length_squared(e.p.xz-draft.center)<sq(3.8f)){
            doorMesh={};
            if(choice.part==HousePart::Deck)houseArt::deck(doorMesh,draft);
            else if(choice.part==HousePart::Roof)houseArt::roof(doorMesh,draft);
            else houseArt::panel(doorMesh,draft,choice.side);
            if(blocksPlayer(doorMesh,choice.part,e.p.xz,w.ground(e.p.x,e.p.z)))
                return fail("Step clear of the work first");
        }
        const bool editing=choice.house>=0&&houses[choice.house].plan.complete();
        if(!delivered){
            if(!useStaged(w,trade.staged))return fail("Staged timber moved");
            inv=std::move(trade.after);
        }
        if(choice.part==HousePart::Deck&&choice.house<0){
            houses.push_back(House{draft,{}});
            lock(w,houses.back());
            ++footprintRevision;
        } else {
            auto& p=houses[choice.house].plan;
            if(choice.part==HousePart::Deck||choice.part==HousePart::Door||
               (choice.part!=HousePart::Roof&&p.panels[choice.side]==HousePart::Door))++footprintRevision;
            p=draft;
        }
        bool laced=weaving;
        std::string message=std::string(houseName(choice.part))+(laced?" laced":" fitted");
        resetSelection();
        rebuild();
        if(delivered){
            if(draft.complete()&&!editing)message="Home built. Open the gate with E.";
        }else if(draft.complete()&&!laced) {
            toggle();
            if(!editing)message="Frame built. Shift+B to lace leafy boughs";
        } else update(w,e,inv);
        feedback=std::move(message);
        return true;
    }

public:
    // Scripting selects the same slot as aiming at a fitted panel. The
    // player still has to be at the site with both boughs and an actual cord.
    template<class W>
    bool clad(W& w,Eye e,Inventory& inv,int slot){
        int id=focus(e);
        if(id<0||slot<1||slot>5)return fail("Aim at the shelter first");
        const auto& p=houses[id].plan;
        if(p.partAt(slot)==HousePart::Empty)return fail("Fit this frame first");
        bool wasActive=active;
        if(!active)toggle();
        weaveSlot=slot;
        bool ok=place(w,e,inv);
        weaveSlot=0;
        if(!wasActive&&active){
            auto message=feedback;
            toggle();
            feedback=std::move(message);
        }
        return ok;
    }

    template<class W>
    bool remove(W& w,Eye e,Inventory& inv) {
        if(survey)return fail("Right-click to cancel the site");
        if constexpr(requires{w.forest.rebuild();})if(freeBuild)return salvage(w,e,inv);
        if(!active)return false;
        int id=focus(e);
        if(id<0)return fail("Aim at a building to reclaim it");
        update(w,e,inv);
        auto& h=houses[id];
        auto& p=h.plan;
        Target t=aim(e,id);
        if(choice.house==id&&choice.part==HousePart::Roof&&p.roof&&(turns||manual==HousePart::Roof))
            t={id,HousePart::Roof,p.gable};
        else if(turns&&choice.house==id&&choice.part!=HousePart::Roof&&p.panels[choice.side]!=HousePart::Empty)
            t={id,p.panels[choice.side],choice.side};
        if(t.part==HousePart::Empty) {
            int nearest=p.nearestSide(e.p.xz);
            if(!p.panelCount())t={id,HousePart::Deck,0};
            else if(p.panels[nearest]!=HousePart::Empty)t={id,p.panels[nearest],nearest};
            else return fail("Aim at a fitted part");
        }
        HousePlan next=p;
        int slot=HousePlan::index(t.part,t.side);
        bool peel=p.courses(slot)>0;
        if(peel){
            next.stock[slot].resize(next.stock[slot].size()-3);
        } else if(t.part==HousePart::Deck){
            if(p.panelCount()||p.roof)return fail("Reclaim the roof and walls first");
            if(p.contains(e.p.xz,body))return fail("Step off the floor first");
        } else if(t.part==HousePart::Roof){
            next.roof=false;
        } else {
            if(p.bearsRoof(t.side))return fail("That wall supports the roof");
            next.panels[t.side]=HousePart::Empty;
            next.open[t.side]=false;
        }
        const auto& installed=p.stock[slot];
        Stock returned(peel?installed.end()-3:installed.begin(),installed.end());
        int setDown=0;
        auto clear=[&](const HouseRect& a){
            return inBounds(a.p+a.x*a.w)&&inBounds(a.p-a.x*a.w)&&
                   !a.touches(e.p.xz,body+.14f)&&!obstacle(w,a,id);
        };
        if(!returnTimber(w,p,inv,returned,setDown,clear))return fail("Make room to reclaim materials");
        if(!peel){next.stock[slot].clear();next.lost[slot]=0;}
        if(t.part==HousePart::Deck){
            release(w,h);
            houses.erase(houses.begin()+id);
        } else p=next;
        if(t.part==HousePart::Deck||t.part==HousePart::Door)++footprintRevision;
        feedback=std::string("Reclaimed ")+describe(stockCost(returned),peel);
        if(setDown)feedback+="   "+std::to_string(setDown)+" set down";
        resetSelection();
        rebuild();
        update(w,e,inv);
        return true;
    }
    bool doorNear(Eye e)const {
        int i=structure.aim(e);return (i>=0&&structure.nodes[i].hinge)||findDoor(e).house>=0;
    }
    bool toggleDoor(Eye e){
        if(int i=structure.aim(e);i>=0&&structure.nodes[i].hinge){
            auto& j=structure.nodes[i];j.open=!j.open;
            Mesh door;shaping::rigid(door,j.member->shape,work::opened(j));
            if(blocksPlayer(door,HousePart::Door,e.p.xz,e.p.y-1.58f)){j.open=!j.open;return fail("Step clear of swing");}
            rebuild();feedback=j.open?"Hinge opened":"Hinge closed";return true;
        }
        auto t=findDoor(e);
        if(t.house<0)return fail("Move closer to the doorway");
        HousePlan& p=houses[t.house].plan;
        V2 q=p.local(e.p.xz,t.side);
        V2 pivot=p.local(houseArt::Gate(p,t.side).pivot.xz,t.side);
        V2 hinge{q.x-pivot.x,pivot.y-q.y};
        if(hinge.x>0&&hinge.y>0&&simd_length_squared(hinge)<sq(p.swing(t.side)+body))
            return fail("Step clear of the gate swing");
        p.open[t.side]=!p.open[t.side];
        doorMesh.v.clear();
        doorMesh.limbs.clear();
        houseArt::panel(doorMesh,p,t.side);
        if(blocksPlayer(doorMesh,t.part,e.p.xz,p.grade(e.p.xz))){
            p.open[t.side]=!p.open[t.side];
            return fail("Step clear of the gate");
        }
        rebuild();
        feedback=p.open[t.side]?"Door open":"Door closed";
        return true;
    }

    bool occupied(V2 p)const{
        for(const auto& h:houses)if(h.plan.contains(p,.102f))return true;
        return false;
    }
    bool fitsBasket(V2 p,float radius)const{
        if(!std::isfinite(radius)||radius<=0)return false;
        for(const auto& h:houses){
            const auto& plan=h.plan;
            if(!plan.footprint(.16f).touches(p,radius))continue;
            if(radius>=r-.16f||!plan.footprint(-radius-.16f).touches(p))return false;
            for(int i=0;i<4;i++)
                if(plan.panels[i]==HousePart::Door&&access(plan,i).touches(p,radius))return false;
        }
        return true;
    }
    bool sheltered(V2 p)const{
        if(!structure.nodes.empty()){
            int covered=0;
            float grade=0,nearest=INFINITY;
            for(auto& j:structure.nodes)if(!j.parent){
                auto d=simd_distance(j.pin.xz,p);
                if(d<nearest){nearest=d;grade=j.pin.y;}
            }
            for(int k=0;k<9;k++){
                V3 q=up(p,grade)+radial(k*tau/9)*.28f;
                V3 hit;
                if(trace(q+Y*1.65f,q+Y*9.f,hit))++covered;
            }
            if(covered>=6)return true;
        }
        for(const auto& h:houses)if(h.plan.complete()&&h.plan.footprint(-.08f).touches(p)
            &&std::none_of(h.plan.lost.begin(),h.plan.lost.end(),[](uint32_t n){return n>0;})
            &&std::find(h.plan.open.begin(),h.plan.open.end(),true)==h.plan.open.end())return true;
        return false;
    }
    float floor(V2 p,float terrain)const{
        return contact.top(solids,p,HousePart::Deck,terrain,terrain+.284f);
    }

    V2 constrain(V2 proposed,V2 previous) const {
        if(!structure.nodes.empty()){
            for(auto& j:structure.nodes)if(!j.parent&&simd_distance(j.pose.origin.xz,proposed)<5&&
               contact.blocked(solids,-1,proposed,j.pin.y))return previous;
        }
        if(houses.empty())return proposed;
        auto blocked=[&](V2 at)->const HousePlan*{
            for(int i=0;i<int(houses.size());i++){
                const auto& p=houses[i].plan;
                if(simd_length_squared(at-p.center)<sq(3.8f)&&contact.blocked(solids,i,at,p.grade(at)))return &p;
            }
            return nullptr;
        };
        // Axis slides are measured in the house's own frame. A diagonal
        // cottage permits the same smooth movement as an axis-aligned one.
        V2 delta=proposed-previous;
        int n=std::max(1,int(ceilf(simd_length(delta)/.118f)));
        V2 at=previous, step=delta/float(n);
        for(int i=0;i<n;i++){
            V2 next=at+step;
            auto* wall=blocked(next);
            if(!wall){at=next;continue;}
            for(V2 axis : {wall->right(),wall->front()}) {
                V2 slide=at+axis*simd_dot(step,axis);
                if(!blocked(slide))at=slide;
            }
        }
        return at;
    }

    bool trace(V3 from,V3 to,V3& hit) const {
        return contact.trace(solids,from,to,hit);
    }
};

} // namespace sw

