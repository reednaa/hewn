#pragma once
#include "ForageSite.hpp"
#include "Inventory.hpp"
#include "ResourceMesh.hpp"
#include "ResourceGeometry.hpp"

namespace sw {

// IDs are stable across collection and restores. A spent cluster retains its
// identity with zero quantity. Its terrain support and mesh are derived data.
struct Survival {
    Inventory inv;
    std::vector<Resource> nodes;
    // Unaltered specimens already have a lossless description in the world
    // seed. A replacement with the same ID (e.g. a chip taken) must be saved.
    std::vector<std::vector<std::weak_ptr<const Artifact>>> original;
    void remember(){
        original.clear();
        for(auto& n:nodes)original.emplace_back(n.objects.begin(),n.objects.end());
    }
    bool untouched(size_t k)const{
        if(k>=original.size()||original[k].size()!=nodes[k].objects.size())return false;
        for(size_t i=0;i<original[k].size();i++)if(original[k][i].lock()!=nodes[k].objects[i])return false;
        return true;
    }
    Mesh mesh;
    int revision=0;
    static constexpr float reach=2.76f;

    bool active(int id) const {
        return id>=0 && id<int(nodes.size()) && !nodes[id].objects.empty();
    }

    V3 focus(int id) const {
        if (!active(id)) return {};
        const Resource& node=nodes[id];
        return node.posed?node.p+node.settled.origin:node.p+Y*node.aimHeight();
    }

    // Useful for replay and agent queries. A tool filter also admits loose
    // materials, e.g. an axe can gather a log that was already cut.
    int nearest(V3 p,Item item,Item tool=Item::Count) const {
        float best=INFINITY;
        int found=-1;
        for (int i=0;i<int(nodes.size());i++) {
            const Resource& node=nodes[i];
            if (!active(i)||node.item()!=item) continue;
            if (validItem(node.tool)&&node.tool!=tool) continue;
            float d=simd_length_squared(p-focus(i));
            if (d<best) {found=i;best=d;}
        }
        return found;
    }

    // Foreground selection tolerates the lower part of the view for sticks
    // at the player's feet. A directly sighted object always wins.
    int target(Eye eye,Item held=Item::Count) const {
        float best=INFINITY;
        int found=-1;
        V3 front=eye.forward();
        for (int i=0;i<int(nodes.size());i++) {
            if (!active(i)) continue;
            V3 d=focus(i)-eye.p;
            float dist=simd_length(d);
            if (dist>reach+nodes[i].radius()||dist<.001f) continue;
            float score=selection(nodes[i],d,dist,front,held);
            if (score<best && !canLift(nodes[i])) score+=.025f;
            if (score<best) {found=i;best=score;}
        }
        return found;
    }

    template<class WorldType>
    Eye approach(const WorldType& w,int id) const {
        if (!active(id)) return w.camera(0);
        V3 q=focus(id);
        Eye best{};
        float score=INFINITY;
        for (int i=0;i<18;i++) {
            float a=(i%2?-1.f:1.f)*((i+1)/2)*tau/18;
            V2 p=q.xz+V2{sinf(a),cosf(a)}*1.55f;
            if (w.terrain?!WorldSpec::inside(p,.25f):(fabsf(p.x)>17.95f||p.y< -1.66f||p.y>21.96f)) continue;
            Eye e{up(p,forage::floor(w,p,w.ground(p.x,p.y))+1.58f)};
            e.lookAt(q);
            float penalty=.013f*i+fabsf(e.p.y-q.y-1.48f);
            if(!w.terrain)penalty+=.058f*std::min(5.f,fabsf(p.x-w.path(p.y)));
            if (penalty>=score) continue;
            if constexpr (requires{w.constrain(p,p);}) {
                if (simd_distance(w.constrain(p,p),p)>.02f) penalty+=5.f;
            } else for (const auto& t:w.trunks) {
                if (simd_distance(t.p,p)<t.radius+.24f) penalty+=5.f;
            }
            if (target(e,nodes[id].tool)!=id||!forage::clearSight(w,e.p,q)) penalty+=10.f;
            if (penalty<score) {score=penalty;best=e;}
        }
        return best;
    }

    // A suggested next step, never a quest lock. Selecting a recipe overrides
    // the default route and resolves shortages from the current bag contents.
    std::string guidance(Item goal=Item::Count) const {
        using enum Item;
        if (!validItem(goal)) {
            if(!inv.has(Stone)&&!inv.has(Assembly))return "Pick up a stone to work an outcrop";
            if(!inv.has(Assembly)){
                if(!inv.has(Stick))return "Gather a branch for a handle";
                if(!inv.has(Cord))return "Twist two fibres into cord";
                return "Drag a branch onto stone to bind it";
            }
            return "Turn a tool to use a different face";
        }
        if (goal==Pack && inv.has(Pack)) return "Frame pack already worn";
        if(goal==Stone)return inv.has(Stone,2)?"Work two stones together":"Gather stones with a pale band";
        const auto* recipe=recipeFor(goal);
        if (!recipe) {
            if (inv.grams()>=inv.capacity()) return "Set down supplies to free space";
            if (goal==Assembly) return "Open the workbench to design a joint";
            if (goal==Stick) return "Pick up forked branches along the path";
            if (goal==Fibre) return "Strip blue flax on golden stems";
            if (goal==Log) return "Collect long fallen poles for shelter";
            return {};
        }
        for (auto s:recipe->inputs) {
            int need=s.count+(s.item==recipe->tool);
            if (inv.has(s.item,need)) continue;
            if (s.item==Stone&&inv.has(Stone)) return "Find a second stone for striking";
            return guidance(s.item);
        }
        if (auto why=inv.reason(goal);!why.empty()) {
            if (goal==Arrow||goal==Axe||goal==Bow||goal==Pick||goal==Spade)
                return "Select a different branch in the pack";
            return why;
        }
        return recipe->action;
    }

    // Only whole objects that actually fit may leave the field. An oversized
    // pole can instead be hauled outside the pack, one at a time.
    int liftCount(const Resource& node) const {
        int64_t available=inv.capacity()*1000LL-stockMilligrams(inv.stock());
        if (node.item()==Item::Pack) {
            if (inv.has(Item::Pack)) return 0;
            available=Inventory::packCapacity*1000LL-stockMilligrams(inv.stock());
        }
        int count=0;
        auto trial=inv;
        for (auto& a:node.objects) {
            if(!trial.put(a))break;
            if (a->milligrams()>available) break;
            available-=a->milligrams();
            ++count;
            if (a->item==Item::Pack) break;
        }
        return count;
    }
    bool canLift(const Resource& node) const {
        return liftCount(node)>0||(node.item()==Item::Log&&!inv.hauled());
    }

    std::string hint(int id,Item =Item::Count) const {
        if (!active(id)) return {};
        const auto& node=nodes[id];
        if(validItem(node.tool))return node.objects[0]->matter.ore?"Strike the rust band to free iron ore":"Strike the embedded stone to loosen it";
        int amount=liftCount(node);
        auto item=node.item();
        if (item==Item::Log&&(amount||!inv.hauled())) {
            auto& a=*node.objects.front();
            int cm=int(lroundf(a.length*100));
            return std::string(amount?"Lift ":"Haul ")+std::to_string(cm)+" cm pole";
        }
        if (!amount) return item==Item::Pack?"Pack already worn":"No carrying room";
        std::string verb=node.tool==Item::Pick?"Free ":node.dropped?"Recover ":item==Item::Fibre?"Strip ":"Gather ";
        return verb+std::to_string(amount)+" "+itemLabel(item,amount);
    }

    bool harvest(int id,Eye eye,Item held=Item::Count) {
        if (!active(id)||target(eye,held)!=id) return false;
        auto& node=nodes[id];
        if(validItem(node.tool))return false; // A real impact must break the ground contact.
        int amount=liftCount(node);
        auto& source=node.objects;
        if (amount>0) {
            if (!inv.put(Stock(source.begin(),source.begin()+amount))) return false;
        } else {
            if (node.item()!=Item::Log||!inv.haul(source.front())) return false;
            amount=1;
        }
        source.erase(source.begin(),source.begin()+amount);
        redraw(id);
        return true;
    }

    struct Contact {
        int id=-1,part=-1,first=-1;
        ArtifactRef object;
        shaping::Frame pose{};
        bool embedded=false;
    };
    Contact contact(int id,int face)const{
        if(!active(id)||id>=int(geometry.size()))return {};
        int first=geometry.first(id);
        int k=0;
        auto& n=nodes[id];
        for(auto& a:n.objects){
            int last=first+int(a->shape.v.size());
            if(face>=first&&face<last)
                return {id,k,first,a,forage::restingFrame(n,*a,ground[id]),validItem(n.tool)};
            ++k;first=last;
        }
        return {};
    }
    bool replace(const Contact& hit,ArtifactRef remnant={}){
        if(!active(hit.id))return false;
        auto& stock=nodes[hit.id].objects;
        if(size_t(hit.part)>=stock.size()||stock[hit.part]!=hit.object)return false;
        if(remnant){
            if(remnant->id!=hit.object->id||remnant->item!=hit.object->item)return false;
            stock[hit.part]=remnant;
        }else stock.erase(stock.begin()+hit.part);
        redraw(hit.id);
        return true;
    }

    // Drop takes already detached material. Discard transfers from inventory.
    // Neither can create an object from a requested kind or count.
    int drop(V3 p,const Stock& objects,V2 direction={}) {
        return place(p,objects,direction,inv);
    }
    int drop(V3 p,ArtifactRef object,V2 direction={}) {
        return drop(p,Stock{std::move(object)},direction);
    }
    int landed(V3 p,const ArtifactRef& object,const shaping::Frame& frame,V2 axis){
        int k=drop(p,object,axis);
        if(k>=0){
            auto& r=nodes[k];r.posed=true;r.settled=frame;
            r.settled.origin-=p;redraw(k);
        }
        return k;
    }
    bool discard(V3 p,Stack which,V2 direction={}) {
        Inventory next=inv;
        Stock chosen;
        if (!next.extract({which},chosen)||place(p,chosen,direction,next)<0) return false;
        inv=std::move(next);
        return true;
    }
    bool discardId(V3 p,uint64_t id,V2 direction={}) {
        Inventory next=inv;
        ArtifactRef chosen;
        if (!next.takeId(id,chosen)||place(p,Stock{chosen},direction,next)<0) return false;
        inv=std::move(next);
        return true;
    }
    template<class Visit>
    void inReach(V3 lo,V3 hi,Visit visit)const{geometry.overlaps(mesh,lo,hi,visit);}
    bool trace(V3 from,V3 to,V3& hit) const {return geometry.trace(mesh,from,to,hit);}

    template<class W>
    void seed(const W& world) {
        inv={};
        forage::populate(world,nodes);
        // The exposed, wedged nodules supply larger pieces than loose spalls.
        int seam=0;
        for(auto& node:nodes)if(validItem(node.tool)&&node.item()==Item::Stone&&++seam%2){
            for(auto& stone:node.objects){
                auto rich=std::make_shared<Artifact>(*stone);
                rich->matter.ore=llround(rich->milligrams()*(.45+.28*random2(rich->seed,2)));
                for(auto& v:rich->shape.v)
                    v.albedo=mixColor(v.albedo,0xcb5627,.65f+.31f*sinf(121*v.y+44*v.x));
                stone=rich;
            }
        }
        restore(world);
    }

    template<class WorldType>
    void restore(const WorldType& world) {
        lastBed=-1;
        ground.clear();
        update(world);
    }

    template<class WorldType>
    void update(const WorldType& world) {
        bool full=lastBed<0||geometry.size()!=nodes.size();
        bool terrain=lastBed!=world.bed.revision;
        if (!full&&!terrain&&pending>=nodes.size()) return;
        ground.resize(nodes.size());
        size_t first=full||terrain?0:pending;
        for (size_t i=first;i<nodes.size();i++) {
            auto& n=nodes[i];
            if (n.objects.empty()) continue;
            float x=n.p.x,z=n.p.z,d=n.item()==Item::Log?.48f*n.objects[0]->length:.21f;
            if constexpr (requires{world.bed.x0;world.bed.x1;world.bed.z0;world.bed.z1;}) {
                const auto& b=world.bed;
                // Edits cannot affect supports entirely outside the active bed.
                if (!full&&i<pending&&!b.terrain&&(x+d<b.x0||x-d>b.x1||z+d<b.z0||z-d>b.z1)) continue;
            }
            float base=world.ground(x,z);
            float h=validItem(n.tool)?base:forage::floor(world,n.p.xz,base);
            V2 grad{};
            if (h<=base) {
                grad={world.ground(x+d,z)-world.ground(x-d,z),
                      world.ground(x,z+d)-world.ground(x,z-d)};
                grad=simd_clamp(grad*(.5f/d),V2{-1.f,-1.f},V2{1.f,1.f});
                if (n.item()==Item::Log&&simd_length_squared(n.axis)>.5f) {
                    V2 span=n.axis*d;
                    float a=world.ground(x-span.x,z-span.y),b=world.ground(x+span.x,z+span.y);
                    grad+=n.axis*((b-a)*(.5f/d)-simd_dot(n.axis,grad));
                    h=std::max(h,.5f*(a+b));
                }
            }
            if (fabsf(n.p.y-h)>.001f||simd_distance(grad,ground[i])>.003f||full) {
                n.p.y=h;
                ground[i]=grad;
                if (!full) redraw(i);
            }
        }
        lastBed=world.bed.revision;
        pending=nodes.size();
        if (full) {
            geometry.clear(mesh);
            for (size_t i=0;i<nodes.size();++i) append(i);
            ++revision;
        }
    }

private:
    ResourceGeometry geometry;
    size_t pending=0;
    std::vector<V2> ground;
    int lastBed=-1;
    int place(V3 p,const Stock& objects,V2 dir,const Inventory& after) {
        float length=simd_length(dir);
        if (objects.empty()||!treeparts::finite(p)||!std::isfinite(length)) return -1;
        Stock retained;
        if (!appendStock(retained,objects)) return -1;
        for (auto& a:objects) {
            if (a->item!=objects.front()->item) return -1;
            if (after.hauled()&&overlaps(after.hauled(),a)) return -1;
            for (auto& b:after.stock()) if (overlaps(a,b)) return -1;
            for (const auto& node:nodes) for (auto& b:node.objects) if (overlaps(a,b)) return -1;
        }
        int id=int(nodes.size());
        uint32_t seed=(hash32(uint32_t(objects.front()->id))&~1u)|uint32_t(objects.size()>1);
        V2 axis=length>.0001f?dir/length:radial((seed&255)*tau/256.f).xz;
        nodes.push_back({p,std::move(retained),Item::Count,seed,true,axis});
        ground.push_back({});
        append(id);
        ++revision;
        return id;
    }
    static float selection(const Resource& n,V3 delta,float distance,V3 front,Item held) {
        float cosine=simd_dot(delta,front)/distance;
        float slack=n.radius()/distance;
        if (cosine<.76f-.41f*slack) return INFINITY;
        float penalty=(validItem(n.tool)&&n.tool!=held)?.035f:0.f;
        return (1.f-cosine)+distance*.007f+penalty;
    }
    void draw(Mesh& out,size_t i) const {
        if (!nodes[i].objects.empty()) resourceMesh(out,nodes[i],ground[i]);
    }
    void append(size_t i) {
        geometry.append(mesh,nodes[i].solid(),[&](Mesh& out){draw(out,i);});
    }
    void redraw(size_t i) {
        geometry.replace(mesh,i,[&](Mesh& out){draw(out,i);});
        ++revision;
    }
};
}
