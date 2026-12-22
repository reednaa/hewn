#pragma once
#include "ResourceGeometry.hpp"
#include "ForageSite.hpp"
#include "StorageArt.hpp"
#include "Inventory.hpp"

namespace sw {

struct Storage {
    bool expanded=false;
    static constexpr int capacity=Basket::capacity;
    static constexpr float reach=2.72f;
    static const Cost& cost() {
        static const Cost bill{{Item::Stick,4},{Item::Fibre,8},{Item::Cord,2}};
        return bill;
    }
    std::vector<Basket> baskets;
    Mesh mesh;
    int revision=0;
    std::string feedback;

    bool valid(int id) const {return id>=0&&id<int(baskets.size());}
    V3 focus(int id) const {return valid(id)?baskets[id].p+Y*.284f:V3{};}
    int nearest(V3 p) const {
        float best=INFINITY;
        int result=-1;
        for (int i=0;i<int(baskets.size());++i) {
            float d=simd_length_squared(p-focus(i));
            if (d<best) {best=d;result=i;}
        }
        return result;
    }
    int target(Eye eye) const {
        V3 front=eye.forward();
        float best=.206f;
        int result=-1;
        for (int i=0;i<int(baskets.size());++i) {
            V3 offset=focus(i)-eye.p;
            float distance=simd_length(offset);
            if (distance<.001f||distance>reach) continue;
            float score=1.f-simd_dot(offset,front)/distance+.009f*distance;
            if (score<best) {best=score;result=i;}
        }
        return result;
    }
    template<class W>
    int target(const W& w,Eye eye) const {
        int id=target(eye);
        return valid(id)&&visible(w,eye.p,focus(id))?id:-1;
    }
    template<class W>
    Eye approach(const W& w,int id) const {
        if (!valid(id)) return w.camera(0);
        V3 q=focus(id);
        float best=INFINITY;
        Eye choice{};
        for (float distance:{1.34f,.88f}) for (int k=0;k<16;k++) {
            float angle=tau*k/16;
            V2 p=q.xz+distance*V2{sinf(angle),cosf(angle)};
            Eye e{up(p,surface(w,p)+1.58f)};
            e.lookAt(q);
            float score=.006f*k+fabsf(e.p.y-q.y-1.296f)+.31f*(1.34f-distance);
            if (target(w,e)!=id) score+=10;
            if constexpr (requires{w.trunks;})
                for (const auto& t:w.trunks) if (simd_distance(t.p,p)<t.radius+.24f) score+=5;
            if (score<best) {best=score;choice=e;}
        }
        return choice;
    }

    // Look farther down for a close placement. Looking shallow still places
    // the basket within the same reach used for retrieval and dismantling.
    static V2 site(Eye eye) {
        float distance=std::clamp(1.47f+(eye.pitch+.65f),.875f,1.854f);
        return eye.p.xz+V2{sinf(eye.yaw),-cosf(eye.yaw)}*distance;
    }

    template<class W>
    bool create(const W& w,Eye eye,Inventory& inv) {
        if (!inv.has(cost())) return fail("Basket needs 4 sticks, 8 fibre and 2 cord");
        V2 p=site(eye);
        if (!inside(p)) return fail("Place the basket inside the valley");
        if constexpr(requires{w.home;})
            if(w.home.marked()&&simd_distance(w.home.position(),p)<Basket::radius+.35f)
                return fail("Leave room for the wind spindle");
        if constexpr (requires{w.housing.fitsBasket(p,Basket::radius);})
            if (!w.housing.fitsBasket(p,Basket::radius))
                return fail("Keep doorways, steps and walls clear");
        for (const auto& b:baskets)
            if (simd_distance(b.p.xz,p)<2*Basket::radius+.04f) return fail("Move away from the other basket");
        if constexpr (requires{w.trunks;})
            for (const auto& t:w.trunks)
                if (simd_distance(t.p,p)<t.radius+Basket::radius) return fail("Move away from the trunk");
        if constexpr (requires{w.survival.nodes;})
            for (const auto& source:w.survival.nodes)
                if (source.count()>0&&simd_distance(source.p.xz,p)<source.radius()+Basket::radius)
                    return fail("Gather or move the material here first");

        float h=surface(w,p),lo=h,hi=h;
        for (int j=0;j<8;j++) {
            float y=surface(w,p+radial(tau*j/8).xz*.232f);
            lo=std::min(lo,y);
            hi=std::max(hi,y);
        }
        bool wet=lo<.068f;
        if constexpr(requires{w.water.height(p);})if(expanded)wet=w.water.height(p)>lo+.015f;
        if (!std::isfinite(h)||wet) return fail("Choose dry ground for the basket");
        if (hi-lo>.248f) return fail("Find a flatter spot for the basket");
        V3 q=up(p,h);
        if (simd_distance(q+Y*.284f,eye.p)>reach||!visible(w,eye.p,q+Y*.284f))
            return fail("Place the basket within clear reach");
        Inventory after=inv;
        Stock frame;
        if (!after.extract(cost(),frame)) return fail("Check your materials");
        if (!basketArt::dimensions(frame).fits()) return fail("Choose long, slender sticks for the ribs");
        inv=std::move(after);
        baskets.push_back({q,eye.yaw,std::move(frame),{}});
        settle(w,true);
        feedback="Wove a storage basket";
        return true;
    }

    bool prefer(int id,uint64_t specimen) {
        if (!valid(id)) return false;
        auto& stock=baskets[id].contents;
        for (auto it=stock.begin();it!=stock.end();++it) if ((*it)->id==specimen) {
            std::rotate(stock.begin(),it,it+1);
            return true;
        }
        return false;
    }
    // Bulk transfer is a prefix of the selection order, measured using each
    // actual mass. The selected object is never skipped to make another fit.
    int transferLimit(int id,const Inventory& inv,Item item,bool deposit) const {
        if (!valid(id)||!validItem(item)) return 0;
        const auto& b=baskets[id];
        int count=0;
        if (deposit) {
            int64_t free=basketArt::limit(b)*1000LL-stockMilligrams(b.contents);
            auto packing=b.pockets.packing;
            auto trial=inv;
            for (auto& a:inv.of(item)) {
                ArtifactRef taken;
                if(!trial.takeId(a->id,taken)||!packing.place(*a,true))break;
                if (!Basket::accepts(*a)||a->milligrams()>free) break;
                if (item==Item::Pack&&inv.grams()-a->grams>Inventory::handCapacity) break;
                free-=a->milligrams();
                ++count;
            }
        } else {
            Inventory trial=inv;
            for (auto& a:b.contents) if (a->item==item) {
                if (!trial.put(a)) break;
                ++count;
            }
        }
        return count;
    }
    // A transfer always moves its entire requested quantity. Positive counts
    // deposit from the pack, negative counts withdraw from this basket.
    bool move(int id,Inventory& inv,Item item,int signedQuantity,uint64_t specimen=0) {
        if (!valid(id)||!validItem(item)) return fail("Choose a basket and an item");
        auto& b=baskets[id];
        bool deposit=signedQuantity>0;
        if (!signedQuantity) return fail("No items fit this transfer");
        Stock chosen,remaining;
        if (deposit) {
            if (!inv.has(item,signedQuantity)) return fail("Too few in your pack");
            Inventory trial=inv;
            if(specimen){
                ArtifactRef object;
                if(signedQuantity!=1||!trial.takeId(specimen,object)||object->item!=item)
                    return fail("Check your selection and carrying weight");
                chosen.push_back(object);
            }else if (!trial.extract({{item,signedQuantity}},chosen))
                return fail("Lighten your pack before storing it");
            for (auto& a:chosen)
                if (!Basket::accepts(*a)) return fail("This timber is too long for a basket");
            if (stockMilligrams(chosen)+stockMilligrams(b.contents)>basketArt::limit(b)*1000LL) return fail("No room in this basket");
            auto packed=b.contents;
            if (!appendStock(packed,chosen)) return fail("Already stored");
            if(!b.pockets.packing.reconcile(packed,true))return fail("No space in this basket");
            b.contents=std::move(packed);
            inv=std::move(trial);
        } else {
            if (signedQuantity< -b.count(item)) return fail("Too few in this basket");
            if(specimen){
                for(auto& obj:b.contents)
                    (obj->id==specimen&&obj->item==item?chosen:remaining).push_back(obj);
                if(signedQuantity!=-1||chosen.size()!=1)return fail("Check your selection");
            }else if (!splitStock(b.contents,{{item,-signedQuantity}},chosen,remaining))
                return fail("No such material in this basket");
            if (!inv.put(chosen)) {
                if (item==Item::Pack&&inv.has(item)) return fail("Frame pack already worn");
                return fail("No carrying room");
            }
            b.contents.swap(remaining);
            b.pockets.packing.reconcile(b.contents,true);
        }
        int count=int(chosen.size());
        feedback=std::string(deposit?"Stored ":"Took ")+std::to_string(count)+" "+itemLabel(item,count);
        redraw(id);
        return true;
    }

    template<class W>
    bool dismantle(const W& w,Eye eye,Inventory& inv) {
        int id=target(w,eye);
        if (!valid(id)) return fail("Look at a nearby basket");
        if (!baskets[id].empty()) return fail("Empty the basket first");
        if (!inv.put(baskets[id].frame)) return fail("Make room for the basket materials");
        baskets.erase(baskets.begin()+id);
        settle(w,true);
        feedback="Recovered sticks, fibre and cord";
        return true;
    }

    template<class W>
    bool restore(const W& w,const std::vector<Basket>& saved) {
        Stock known;
        for (size_t i=0;i<saved.size();i++) {
            const auto& b=saved[i];
            if (!inside(b.p.xz)||!std::isfinite(b.p.y)||!std::isfinite(b.yaw)||stockMilligrams(b.contents)>basketArt::limit(b)*1000LL)
                return fail("Invalid basket contents or placement");
            if (stockCost(b.frame)!=cost()||!appendStock(known,b.frame)||!appendStock(known,b.contents)||
                !basketArt::dimensions(b.frame).fits())
                return fail("Missing or repeated basket materials");
            for (const auto& a:b.contents) if (!Basket::accepts(*a))
                return fail("Oversized basket contents");
            for (size_t j=0;j<i;j++)
                if (simd_distance(saved[j].p.xz,b.p.xz)<2*Basket::radius)
                    return fail("Overlapping baskets");
        }
        if (&saved!=&baskets) baskets=saved;
        settle(w,true);
        feedback.clear();
        return true;
    }

    template<class W>
    bool restore(const W& w) {return restore(w,baskets);}

    template<class W>
    void update(const W& w) {
        if (lastBed==w.bed.revision&&lastFloor==floorRevision(w)&&slopes.size()==baskets.size()) return;
        settle(w,false);
    }

    // Trace a struck triangle back to one rib, strand or piece of cargo.
    // Contents are independent bodies. Failure of the tensioned weave
    // releases all original components at their current mounted positions.
    template<class W,class Hit,class Launch>
    bool impact(const W& w,const Hit& hit,Launch launch){
        int id=hit.source;
        if(!valid(id))return false;
        auto& b=baskets[id];
        int face=hit.face-geometry.first(id);
        Mesh working;
        std::vector<basketArt::Placement> parts;
        basketArt::emit(working,b,slopes[id],&parts);
        for(auto& p:parts){
            if(face<p.first||face>=p.end)continue;
            float work=hit.energy*sq(saturate(-simd_dot(unit(hit.motion),hit.normal)));
            auto& a=*p.object;
            if(!p.bound){
                if(work<a.grams*.00065f)return false;
                launch(p.object,p.pose,work*.19f);
                b.contents.erase(std::find(b.contents.begin(),b.contents.end(),p.object));
                redraw(id);
                feedback="Knocked "+std::string(itemName(a.item))+" out of the basket";
                return true;
            }
            float strain=a.item==Item::Stick?sq(a.diameter)*10200.f:
                a.item==Item::Cord?1.72f+.006f*a.grams:.38f+.01f*a.grams;
            if(work<strain)return false;
            float total=0;
            for(auto& part:parts)total+=part.object->grams;
            for(auto& part:parts)launch(part.object,part.pose,(work-strain)*.12f*part.object->grams/total);
            baskets.erase(baskets.begin()+id);
            settle(w,true);
            feedback="Basket split   "+std::to_string(parts.size())+" loose parts";
            return true;
        }
        return false;
    }

    template<class Visit>
    void inReach(V3 lo,V3 hi,Visit visit)const{geometry.overlaps(mesh,lo,hi,visit);}
    bool trace(V3 from,V3 to,V3& hit) const {
        return geometry.trace(mesh,from,to,hit);
    }

    V2 constrain(V2 p,V2 previous) const {
        constexpr float limit=Basket::radius+.206f;
        for (const auto& b:baskets) {
            V2 offset=p-b.p.xz;
            if (simd_length_squared(offset)>=sq(limit)) continue;
            if (simd_length_squared(offset)<1.e-8f) offset=previous-b.p.xz;
            if (simd_length_squared(offset)<1.e-8f) offset={1,0};
            p=b.p.xz+simd_normalize(offset)*limit;
        }
        return p;
    }

private:
    ResourceGeometry geometry;
    std::vector<V2> slopes;
    int lastBed=-1,lastFloor=-1;
    bool fail(std::string note) {feedback=std::move(note);return false;}
    bool inside(V2 p) const {
        if(expanded)return WorldSpec::inside(p,.42f);
        return fabsf(p.x)<=17.58f&&p.y>=-1.28f&&p.y<=21.58f;
    }
    template<class W>
    static int floorRevision(const W& w) {
        if constexpr (requires{w.housing.footprintRevision;}) return w.housing.footprintRevision;
        return 0;
    }
    template<class W>
    static float surface(const W& w,V2 p) {
        return forage::floor(w,p,w.ground(p.x,p.y));
    }
    template<class W>
    static bool visible(const W& w,V3 from,V3 to) {
        V3 hit;
        if constexpr (requires{w.survival.trace(from,to,hit);})
            if (w.survival.trace(from,to,hit)) return false;
        return forage::clearSight(w,from,to);
    }
    template<class W>
    void settle(const W& w,bool force) {
        force=force||slopes.size()!=baskets.size();
        slopes.resize(baskets.size());
        for (size_t i=0;i<baskets.size();i++) {
            auto& b=baskets[i];
            V2 p=b.p.xz;
            float h=surface(w,p);
            V2 dx{.205f,0},dz{0,.205f};
            V2 gradient{surface(w,p+dx)-surface(w,p-dx),surface(w,p+dz)-surface(w,p-dz)};
            gradient=simd_clamp(gradient/.41f,V2{-.51f,-.51f},V2{.51f,.51f});
            if (force||fabsf(b.p.y-h)>.001f||simd_distance(gradient,slopes[i])>.003f) {
                b.p.y=h;
                slopes[i]=gradient;
                if (!force) redraw(i);
            }
        }
        lastBed=w.bed.revision;
        lastFloor=floorRevision(w);
        if (force) {
            geometry.clear(mesh);
            for (size_t i=0;i<baskets.size();++i)
                geometry.append(mesh,true,[&](Mesh& out){basketArt::emit(out,baskets[i],slopes[i]);});
            ++revision;
        }
    }
    void redraw(size_t i) {
        geometry.replace(mesh,i,[&](Mesh& out){basketArt::emit(out,baskets[i],slopes[i]);});
        ++revision;
    }
};
}
