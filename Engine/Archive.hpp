#pragma once
#include "World.hpp"
#include <cstring>
#include <unordered_map>
#include <unordered_set>
#include <filesystem>
#include <fstream>
#include <span>
#include <source_location>
#include <stdexcept>
#include <type_traits>

namespace sw::archive {

using Bytes=std::vector<uint8_t>;
constexpr size_t maxSize=192u*1024u*1024u;
inline void check(bool ok,std::source_location at=std::source_location::current()){
    if(!ok)throw std::runtime_error("Damaged or incompatible save at "+std::to_string(at.line()));
}
inline constexpr int generatedMagic=0x48575631;
inline bool worldSeed(const Bytes& bytes,uint64_t& seed){
    if(bytes.size()<16)return false;
    int magic=0;
    std::memcpy(&magic,bytes.data(),4);
    if(magic!=generatedMagic)return false;
    std::memcpy(&seed,bytes.data()+8,8);return true;
}
template<bool reading>
struct Archive {
    std::span<const uint8_t> src{};
    Bytes out;
    size_t cursor=0;
    int version=17;
    bool generated=false;
    template<class T>
    void scalar(T& t){
        static_assert(std::is_arithmetic_v<T>);
        if constexpr(reading){
            check(cursor+sizeof(T)<=src.size());
            std::memcpy(&t,src.data()+cursor,sizeof(T));
            cursor+=sizeof(T);
            if constexpr(std::is_floating_point_v<T>)check(std::isfinite(t)&&std::abs(t)<1.e8);
        }else{
            auto* p=reinterpret_cast<const uint8_t*>(&t);
            out.insert(out.end(),p,p+sizeof(T));
        }
    }
    void value(bool& v){
        uint8_t t=v;
        scalar(t);check(t<=1);v=t;
    }
    void value(Item& item){
        uint8_t i=uint8_t(item);scalar(i);check(i<=uint8_t(Item::Count));item=Item(i);
    }
    template<class T>void value(T& v){scalar(v);}
    void value(V3& v){
        float p[3]={v.x,v.y,v.z};
        for(auto& f:p)scalar(f);
        v={p[0],p[1],p[2]};
    }
    void value(V2& v){
        float a=v.x,b=v.y;scalar(a);scalar(b);v={a,b};
    }
    void value(Mix& mix){
        for(auto& amount:mix.amount){
            scalar(amount);check(amount>=0&&amount<Units(1000000)*1000000000);
        }
        list(mix.portions,1000000,[&](Portion& p){
            (*this)(p.start,p.count,p.source,p.kind);
            check(p.source<(generated?WorldSpec::sites:Bed::count)&&p.kind<Count&&p.count>0&&uint64_t(p.start)+p.count<=UINT32_MAX);
        });
        check(mix.accounted());
    }
    template<class... T>void operator()(T&... t){(value(t),...);}
    void expect(int reference){
        int read=reference;
        scalar(read);check(reference==read);
    }
    template<class T,class F>void list(std::vector<T>& a,size_t maximum,F fields){
        uint32_t count=uint32_t(a.size());
        scalar(count);
        check(count<=maximum);
        if constexpr(reading)a.resize(count);
        for(auto& row:a)fields(row);
    }
    void soil(World& w){
        auto& b=w.bed;
        auto& tool=w.tool;
        Mix before;
        if constexpr(reading)if(!generated)before=b.inventory();
        auto changed=[](const Column& c){return c.initial!=c.top+c.subsoil||c.loose.volume()!=0;};
        int n=0;
        int limit=generated?WorldSpec::sites:Bed::count;
        auto cursor=b.modified.begin();
        if constexpr(!reading){
            if(generated)n=int(b.modified.size());
            else for(auto& c:b.cells)n+=changed(c);
        }
        scalar(n);check(n>=0&&n<=limit);
        int id=-1;
        for(int i=0;i<n;i++){
            int next=id+1;
            if constexpr(!reading){
                if(generated)next=*cursor++;
                else while(next<Bed::count&&!changed(b.cells[next]))next++;
            }
            scalar(next);check(next>id&&next<limit);
            id=next;
            int slot=generated?b.activate(id):id;
            auto& c=b.cells[slot];
            Units top=c.top,subsoil=c.subsoil;
            (*this)(top,subsoil,c.loose);
            if constexpr(reading){
                check(top>=0&&top<=c.top&&subsoil>=0&&subsoil<=c.subsoil);
                c.top=top;c.subsoil=subsoil;
                check(c.loose.volume()<Units(500000000));
                b.touch(slot);
            }
        }
        if constexpr(reading){
            b.active.clear();
            std::fill(b.queued.begin(),b.queued.end(),0);
        }
        list(b.active,limit,[&](int& i){
            int source=i;
            if constexpr(!reading)if(generated)source=b.cells[i].source;
            scalar(source);check(source>=0&&source<limit);
            if constexpr(reading)i=generated?b.activate(source):source;
            if constexpr(reading){check(!b.queued[i]);b.queued[i]=1;}
        });
        (*this)(tool.load,tool.escaped,tool.strokes,tool.ticks,tool.random.seed,tool.target,tool.direction,
                tool.remainder,tool.resistance,tool.progress,tool.tilt,tool.release,tool.primitive,tool.equipped);
        check(tool.strokes>=0&&tool.ticks>=0&&tool.ticks<2000000000&&std::abs(tool.remainder)<.03&&
              tool.load.volume()<=tool.capacity&&tool.progress>=-1.f&&tool.progress<1.2f&&tool.tilt>=0&&tool.tilt<=1);
        list(tool.parcels,10000,[&](Parcel& p){
            (*this)(p.p,p.v,p.rotation,p.matter,p.radius,p.age,p.bounces,p.seed);
            check(p.age>=0&&p.age<=6.f&&p.radius>=0&&p.radius<1.f&&p.bounces>=0&&p.bounces<=1);
            check(p.matter.volume()<litre);
        });
        if constexpr(reading){
            b.updateMeshes();
            if(!generated)check(b.inventory()+tool.inventory()==before);
        }
        check(b.conserved(tool.inventory()));
    }
    void meadow(World& w){
        auto& m=w.meadow;
        auto& mover=m.mower;
        expect(int(m.stems.size()));
        auto before=reading?m.total():int64_t(0);
        (*this)(m.clock,m.remainder,m.random.seed,m.cuts,mover.clearance,mover.equipped);
        check(m.cuts>=0&&m.cuts<=1000000&&
              m.clock>=0&&std::abs(m.remainder)<.02&&mover.clearance>=.04f&&mover.clearance<=.24f);
        for(auto& cut:m.retained){scalar(cut);check(cut>=0&&cut<=1.f);}
        [&]<class M>(M& meadow){
            if constexpr(requires{meadow.archive(*this,reading);})check(meadow.archive(*this,reading));
        }(m);
        auto clipping=[&](auto& c){
            (*this)(c.source,c.lo,c.hi,c.p,c.velocity,c.axis,c.spin,c.age);
            if constexpr(requires{c.archive(*this);})check(c.archive(*this));
            check(c.source>=0&&c.source<int(m.stems.size())&&c.lo>=0&&c.lo<=c.hi&&c.hi<=1.f);
        };
        list(m.airborne,100000,clipping);
        list(m.outside,1000000,clipping);
        list(m.settled,1000000,clipping);
        check(m.conserved());
        if constexpr(reading){
            m.bedRevision=w.bed.revision;
            for(size_t i=0;i<m.checked.size();i++)m.checked[i]=generated?w.bed.stamps[i]:w.bed.patches[i].revision;
            m.revision++;m.landingRevision++;
            check(m.total()==before);
        }
    }
    std::unordered_map<uint64_t,ArtifactRef> library;
    std::unordered_set<uint64_t> held,parents;
    void geometry(Mesh& m){
        static_assert(std::is_trivially_copyable_v<Vertex>);
        uint32_t count=uint32_t(m.v.size());
        (*this)(m.treeId,count);
        check(count&&count%3==0&&count<4000000);
        size_t n=sizeof(Vertex)*size_t(count);
        if constexpr(reading){
            check(cursor+n<=src.size());
            m.v.resize(count,Vertex({},Y,0,0));
            std::memcpy(m.v.data(),src.data()+cursor,n);
            cursor+=n;
            for(const auto& v:m.v){
                auto p=shaping::xyz(v);
                check(treeparts::finite(p)&&simd_length_squared(p)<4.e6f);
                check((v.attrs&255)<=Loose);
            }
        }else{
            check(n+out.size()<maxSize);
            auto* p=reinterpret_cast<const uint8_t*>(m.v.data());
            out.insert(out.end(),p,p+n);
        }
        list(m.limbs,std::min<size_t>(count/3,65536),[&](TreeLimb& l){
            uint32_t role=uint32_t(l.role);
            (*this)(l.a,l.b,l.r0,l.r1,l.u0,l.u1,l.attach,l.parent,l.uid,l.first,l.count,
                    l.sides,l.grams,l.extraMg,l.faces,l.quads,l.netVolume,role);
            check(role<=uint32_t(TreeRole::Foliage)&&l.grams<=10000000);
            l.role=TreeRole(role);
        });
        check(m.treeId?treeparts::valid(m):m.limbs.empty());
        std::unordered_set<uint32_t> grids;
        list(m.grids,m.limbs.size(),[&](WoodGrid& g){
            (*this)(g.origin,g.x,g.y,g.z,g.pitch,g.nx,g.ny,g.nz,g.uid);
            if(version>=13)scalar(g.grain);
            check(g.nx>0&&g.nx<=1025&&g.nz==g.nx&&g.ny>0&&g.ny<65536&&g.pitch==WoodGrid{}.pitch);
            check(fabsf(simd_length(g.x)-1)<.003f&&fabsf(simd_length(g.y)-1)<.003f&&
                  simd_distance(cross(g.x,g.y),g.z)<.003f);
            check(grids.insert(g.uid).second&&std::any_of(m.limbs.begin(),m.limbs.end(),
                [&](const auto& l){return l.uid==g.uid&&l.role!=TreeRole::Foliage;}));
            size_t cells=size_t(g.layer())*g.ny;
            check(cells<=INT32_MAX);
            // Preserve the source taper and original addresses after a
            // split. Recreate the implicit columns before restoring the
            // excised atoms and individual broken bonds.
            float length=0,r0=0,r1=0;
            int sides=0,first=g.state.first,last=g.state.last;
            uint32_t count=0;
            if constexpr(!reading){
                check(g.state.base&&g.state.size()==cells&&g.bonds.size()==cells);
                const auto& t=*g.state.base;
                length=t.length;r0=t.r0;r1=t.r1;sides=t.sides;
                g.changes([&](int,uint8_t){++count;});
            }
            (*this)(length,r0,r1,sides,first,last,count);
            check(length>0&&length<400&&r0>0&&r1>=0&&std::max(r0,r1)<4&&sides>=3&&sides<=16);
            check(0<=first&&first<last&&last<=g.ny&&count<=cells);
            check(g.ny==int(ceilf(length/g.pitch))&&g.nx==2*int(ceilf(std::max(r0,r1)/g.pitch))+1);
            if constexpr(reading){
                check(cursor+size_t(count)*5<=src.size());
                g.initialize(length,r0,r1,sides);
                g.mask(first,last);
                int previous=-1;
                for(uint32_t n=0;n<count;n++){
                    int id=0;uint8_t bits=0;
                    (*this)(id,bits);
                    check(id>previous&&g.solid(id)&&bits>=1&&bits<=(version>=13?17:16));
                    previous=id;
                    if(bits>=16)check(g.erase(id,bits==16));
                    else for(int axis=0;axis<4;axis++)if(bits&(1<<axis))check(g.sever(id,axis));
                }
            }else{
                check(out.size()+size_t(count)*5<maxSize);
                g.changes([&](int id,uint8_t bits){(*this)(id,bits);});
            }
        });
    }
    void pose(shaping::Frame& p){
        (*this)(p.origin,p.x,p.y,p.z);
        check(simd_length(p.origin)<500&&fabsf(simd_length(p.x)-1.f)<.002f&&
              fabsf(simd_length(p.y)-1.f)<.002f&&simd_distance(cross(p.x,p.y),p.z)<.003f);
    }
    // A reference can occur many times in the history of a split. Exactly
    // one object definition is written for each identity. Parent references
    // cannot also occur as independent objects in any live location.
    void specimen(ArtifactRef& entry,int depth=0){
        uint64_t id=entry?entry->id:0;
        scalar(id);
        check(id&&depth<32);
        if(!depth)check(held.insert(id).second);
        else parents.insert(id);
        auto [it,added]=library.try_emplace(id,nullptr);
        if(!added){
            check(bool(it->second));
            if constexpr(reading)entry=it->second;
            else check(entry==it->second);
            return;
        }
        std::shared_ptr<Artifact> a;
        if constexpr(reading)a=std::make_shared<Artifact>();
        else a=std::make_shared<Artifact>(*entry);
        a->id=id;
        (*this)(a->item,a->grams,a->seed,a->length,a->diameter,a->flex,a->curve);
        check(validItem(a->item)&&a->grams>=0&&a->grams<=10000000&&a->length>=0&&a->length<100.f&&
            a->diameter>=0&&a->diameter<50.f&&a->flex>=0&&a->flex<=1.f);
        scalar(a->extraMg);
        if(version>=17){
            (*this)(a->cellSeed,a->cellOrigin,a->damageNormal);
            check(simd_length(a->cellOrigin)<500&&simd_length(a->damageNormal)<1.001f);
        }
        if(version>=15){
            auto& m=a->matter;
            (*this)(m.ore,m.iron,m.carbon,m.slag,m.temperature);
            check(m.valid(a->milligrams()));
            std::vector<char> bytes(a->name.begin(),a->name.end());
            list(bytes,96,[&](char& c){scalar(c);check(c);});
            if constexpr(reading)a->name.assign(bytes.begin(),bytes.end());
        }
        list(a->ancestors,256,[&](uint64_t& parent){scalar(parent);check(parent&&parent!=id);});
        scalar(a->mineralOrigin);
        list(a->sourceCells,1000000,[&](int& cell){scalar(cell);check(cell>=0);});
        for(auto parent:a->ancestors)parents.insert(parent);
        (*this)(a->wear,a->damageWork,a->grip,a->anchor,a->offset,a->angles,a->jointLimit,a->jointLoad);
        check(a->wear>=0 && a->damageWork>=0 && a->jointLimit>=0 && a->jointLoad>=0);
        bool cracked=bool(a->mineralState);
        value(cracked);
        if(cracked){
            check(a->item==Item::Stone);
            auto h=a->mineralState?std::make_shared<MineralState>(*a->mineralState):std::make_shared<MineralState>();
            scalar(h->initialMg);
            if(version>=17)value(h->legacy);else if constexpr(reading)h->legacy=true;
            check(h->initialMg>=a->milligrams());
            geometry(h->original);
            StoneRock rock;
            check(mineral::source(rock,h->original,int(h->original.v.size()),0,int(a->seed),h->legacy,a.get()));
            check(rock.original.v.size()==h->original.v.size());
            int prev=-1;
            list(h->removed,100000,[&](int& id){
                scalar(id);check(id>prev&&id<rock.count());prev=id;
            });
            std::unordered_set<int> crackedIds;
            list(h->cracks,100000,[&](MineralState::Crack& c){
                (*this)(c.atom,c.joules);
                check(c.atom>=0&&c.atom<rock.count()&&c.joules>0&&crackedIds.insert(c.atom).second&&
                    !std::binary_search(h->removed.begin(),h->removed.end(),c.atom));
            });
            a->mineralState=h;
        }
        geometry(a->shape);
        list(a->parts,256,[&](ArtifactRef& input){specimen(input,depth+1);});
        check(validArtifact(a));
        if(a->shape.treeId)check(a->milligrams()==treeparts::milligrams(a->shape));
        if(a->parts.size()>1)check(stockMilligrams(a->parts)==a->milligrams());
        if(a->parts.size()==1)check(a->parts[0]->milligrams()>=a->milligrams());
        if(a->item==Item::Bow)check(workshop::profile(a->parts).span>0);
        if(a->item==Item::Spade)check(stockCount(a->parts,Item::Stone)==2);
        if constexpr(reading)entry=a;
        library[id]=entry;
    }
    void stock(Stock& items,size_t limit=4096){
        list(items,limit,[&](ArtifactRef& a){specimen(a);});
    }
    void woods(World& w){
        auto& f=w.forest;
        expect(int(f.trees.size()));
        (*this)(f.cuts,f.chips.seed);
        auto& impacts=f.landing;
        (*this)(impacts.stoneAtoms,impacts.rockImpacts,impacts.displaced,impacts.peakStone,impacts.peakEarth,impacts.point);
        (*this)(impacts.branchBreaks,impacts.branchBonds,impacts.peakStrain,impacts.peakBend,impacts.breakPoint);
        check(impacts.stoneAtoms>=0&&impacts.rockImpacts>=0&&impacts.displaced>=0&&
              impacts.branchBreaks>=0&&impacts.branchBonds>=0&&impacts.peakStrain>=0&&impacts.peakBend>=0);
        for(auto& tree:f.trees){
            auto& cut=tree.cut;
            (*this)(cut.removed,cut.direction,cut.pivot,cut.moving,cut.radius,cut.felled,cut.changed);
            check(cut.removed>=0&&cut.radius>=0&&cut.radius<10&&!(cut.moving&&cut.felled));
            check(cut.changed||(!cut.removed&&!cut.moving&&!cut.felled));
            if(cut.changed){
                auto expected=tree.shape.treeId;
                geometry(tree.shape);check(expected&&tree.shape.treeId==expected);
            }
            value(tree.stir);
            check(tree.stir>=0&&tree.stir<1);
            if(tree.stir>0){
                if constexpr(reading)check(tree.leaves.fit(tree.shape)&&!tree.leaves.points.empty());
                for(auto& p:tree.leaves.points){
                    (*this)(p.shift,p.velocity);
                    check(simd_length(p.shift)<100&&simd_length(p.velocity)<500);
                }
            }
        }
        std::unordered_set<int> hinges;
        if constexpr(reading)f.wood.clear();
        list(f.wood,8192,[&](Downwood& body){
            bool carried=bool(body.record);
            (*this)(body.id,body.grams,body.hinge,body.resting,carried);
            pose(body.pose);
            if(carried){
                specimen(body.record);
                if constexpr(reading)body.shape=body.record->shape;
                check(body.record->id==body.id&&body.shape.treeId&&body.record->grams==body.grams);
            }else{
                check(body.id&&held.insert(body.id).second);
                geometry(body.shape);
                check(body.shape.treeId!=0);
            }
            check(body.grams>0&&Downwood::weigh(body.shape)==body.grams);
            check(body.hinge>=-1&&body.hinge<int(f.trees.size()));
            auto& motion=body.motion;
            if constexpr(reading)if(!body.resting)check(motion.fit(body.shape,body.grams));
            (*this)(motion.velocity,motion.omega,motion.quiet);
            auto& branches=motion.branches;
            bool hasBends=!branches.bends.empty();
            value(hasBends);
            if(hasBends){
                if constexpr(reading)check(branches.fit(body.shape)&&!branches.bends.empty());
                for(auto& b:branches.bends){
                    (*this)(b.angle,b.rate);
                    check(simd_length(b.angle)<4&&simd_length(b.rate)<10000);
                }
                if constexpr(reading)branches.refresh();
            }
            auto& leaves=body.leaves;
            bool flex=!leaves.points.empty();
            (*this)(flex,body.stir);
            check(body.stir>=0&&body.stir<1&&(!body.stir||flex));
            if(flex){
                if constexpr(reading)check(leaves.fit(body.shape)&&!leaves.points.empty());
                for(auto& p:leaves.points){
                    (*this)(p.shift,p.velocity);
                    check(simd_length(p.shift)<100&&simd_length(p.velocity)<500);
                }
            }
            check(motion.quiet>=0&&simd_length(motion.velocity)<500&&simd_length(motion.omega)<10000);
            if(body.hinge>=0){
                auto& b=body.bridge;
                (*this)(b.local,b.anchor,b.axis,b.angle);
                list(b.ties,500000,[&](wood::Bridge::Tie& t){
                    (*this)(t.atom,t.lever,t.failure,t.force);
                    check(t.atom>=0&&t.lever>0&&t.failure>0&&t.force>0);
                });
                check(b.ties.empty()||fabsf(simd_length(b.axis)-1.f)<.002f);
                auto& tree=f.trees[body.hinge];
                check(tree.cut.moving==body.id&&!body.resting&&tree.shape.treeId==body.shape.treeId);
                check(hinges.insert(body.hinge).second);
            }
        });
        for(int i=0;i<int(f.trees.size());i++)check(f.trees[i].falling()==hinges.contains(i));
        auto& debris=f.debris;
        expect(int(debris.natural));
        size_t index=0;
        list(debris.chips,500000,[&](WoodChip& chip){
            // Existing leaves are regenerated from their seed and keep
            // their exact original geometry. Only their motion can change.
            if(index++<debris.natural){
                check(chip.foliage&&chip.origin&&chip.uid);
                expect(int(chip.uid));
                (*this)(chip.settled,chip.age);
                check(chip.age>=0);
                pose(chip.pose);
                if(!chip.settled)(*this)(chip.velocity,chip.omega);
                else if constexpr(reading)chip.velocity=chip.omega={};
                return;
            }
            (*this)(chip.origin,chip.uid,chip.milligrams,chip.velocity,chip.omega,chip.age,chip.settled,chip.foliage,chip.crushed,chip.mineral);
            auto& matter=chip.matter;
            if(version>=17&&chip.mineral){
                (*this)(matter.ore,matter.iron,matter.carbon,matter.slag,matter.temperature,chip.cellSeed,chip.cellOrigin);
                check(simd_length(chip.cellOrigin)<500);
            }else if(version>=15&&version<17){
                int ore=int(matter.ore);scalar(ore);matter.ore=ore;
            }
            check(chip.origin&&chip.milligrams>0&&chip.age>=0&&matter.valid(chip.milligrams));
            list(chip.atoms,1000000,[&](int& id){scalar(id);check(id>=0);});
            check(!chip.atoms.empty());
            pose(chip.pose);
            geometry(chip.shape);
        });
        check(debris.chips.size()>=debris.natural);
        if constexpr(reading)debris.rebuild();
        if constexpr(reading){
            f.bedRevision=w.bed.revision;
            f.rebuild(true);
        }
    }
    void minerals(World& w){
        list(w.stoneDamage.rocks,100000,[&](StoneRock& rock){
            (*this)(rock.face,rock.milligrams);
            if(version>=17)value(rock.grid.legacy);else if constexpr(reading)rock.grid.legacy=true;
            check(rock.face>=0&&rock.face%3==0&&rock.milligrams>=0);
            list(rock.grid.pages,mineral::Grid::maxPages,[&](uint64_t& key){scalar(key);});
            list(rock.removed,16000000,[&](int& id){scalar(id);check(id>=0);});
            list(rock.wear,1000000,[&](StoneWear& h){
                (*this)(h.atom,h.work);
                check(h.atom>=0&&h.work>=0);
            });
        });
        if constexpr(reading){
            check(w.stoneDamage.restore(w));
            w.indexRocks();
        }
    }
    void forearm(Forearm& arm){
        expect(0x41524d31);
        if constexpr(reading)arm.active=true;
        (*this)(arm.lane,arm.blood,arm.reach,arm.view.p,arm.view.yaw,arm.view.pitch,arm.view.fov);
        (*this)(arm.inspecting,arm.turn);
        check(arm.turn>=0&&arm.turn<=1);
        check(arm.lane>=0&&arm.lane<Forearm::laneCount&&arm.blood>=0&&arm.blood<=1&&arm.reach>=0&&arm.reach<=1);
        check(simd_length(arm.view.p)<500&&fabsf(arm.view.pitch)<=1.58f&&arm.view.fov>15&&arm.view.fov<145);
        pose(arm.pose);
        int count=int(arm.cuts.size());
        scalar(count);
        check(count>=0&&count<=Forearm::rows*Forearm::width*Forearm::width);
        if constexpr(reading){
            int last=-1;
            for(int i=0;i<count;i++){
                int id=0;float damage=0;
                (*this)(id,damage);
                check(id>last&&id<Forearm::rows*Forearm::width*Forearm::width&&damage>0&&damage<=1);
                auto kind=Forearm::tissue(Forearm::site(id));
                check(kind!=Forearm::Air);
                arm.damage(id,kind,damage);
                last=id;
            }
        }else for(auto [id,damage]:arm.cuts)(*this)(id,damage);
    }
    void blood(Blood& flow,const BloodGrid& grid,int parts,float reserve,float cavity){
        expect(0x424c4f44);expect(1); // BLOD
        int count=int(grid.cells.size());
        if constexpr(!reading)flow.init(grid,reserve,cavity);
        (*this)(flow.outDue,flow.inDue,flow.beat,flow.prior,flow.serial);
        check(flow.outDue>=0&&flow.outDue<50000&&flow.inDue>=0&&flow.inDue<1&&flow.beat>=0&&flow.beat<1);
        list(flow.state,count,[&](uint8_t& s){scalar(s);check(s<=Blood::Trapped);});
        check(int(flow.state.size())==count);
        if constexpr(reading){
            flow.remaining=int(std::count(flow.state.begin(),flow.state.end(),Blood::Wet));
            flow.inside=int(std::count(flow.state.begin(),flow.state.end(),Blood::Trapped));
        }
        check(fabsf(flow.remaining-reserve*count)<.51f&&fabsf(flow.inside-cavity*count)<.51f);
        check(flow.prior>=0&&flow.prior<=count&&flow.outside()>=0);
        list(flow.drops,count,[&](Blood::Drop& d){
            (*this)(d.part,d.p,d.v,d.mouth,d.normal,d.travel,d.age,d.jet,d.seed,d.film);
            check(d.part>=0&&d.part<parts&&d.travel>=0&&d.travel<.2f&&d.age>=0&&d.jet>=0&&d.jet<=6);
            check(simd_length(d.p)<1000&&simd_length(d.v)<200&&simd_length(d.mouth)<.5f);
            check(fabsf(simd_length(d.normal)-1)<.005f);
        });
        int total=int(flow.drops.size());
        list(flow.spots,count,[&](Blood::Spot& s){
            (*this)(s.p,s.units);
            check(simd_length(s.p)<1000&&s.units>0&&s.units<=count);
            total+=s.units;check(total<=count);
        });
        check(flow.outside()==total);
    }
    void circulation(anatomy::Human& body){
        auto& pump=body.circuit;
        auto& blood=body.fluid;
        pump.init(blood);
        // The first BLOD format predates transport. Its wet packet list
        // still gives a valid starting distribution for the circuit.
        constexpr int tag=0x50554d50;
        if constexpr(reading){
            int next=0;
            if(cursor+sizeof(int)<=src.size())std::memcpy(&next,src.data()+cursor,sizeof(int));
            if(next!=tag)return;
        }
        expect(tag);expect(1);
        (*this)(pump.rate,pump.output,pump.returnFlow,pump.beats);
        check(pump.rate>=0&&pump.rate<5&&pump.output>=0&&pump.returnFlow>=0&&pump.beats>=0);
        std::vector<uint8_t> seen(blood.state.size());
        int total=0;
        for(auto& c:pump.channels){
            (*this)(c.pressure,c.displacement,c.leak,c.internal);
            check(c.pressure>=0&&c.displacement>=0&&c.displacement<4096&&c.leak>=0&&c.internal>=0);
            list(c.packets,blood.remaining-total,[&](uint16_t& id){
                scalar(id);
                check(id<seen.size()&&!seen[id]&&blood.state[id]==Blood::Wet);
                seen[id]=1;++total;
            });
        }
        check(total==blood.remaining);
        for(auto& e:pump.edges){
            scalar(e.remainder);
            check(e.remainder>=0&&e.remainder<1);
        }
        total=0;
        list(pump.trapped,anatomy::Parts,[&](auto& p){
            (*this)(p.part,p.at,p.units);
            check(p.part>=0&&p.part<anatomy::Parts&&simd_length(p.at)<.5f&&p.units>0&&p.units<=blood.inside);
            total+=p.units;
        });
        check(total==blood.inside);
    }
    void physiology(World& w){
        int tag=0;
        if constexpr(reading){
            if(cursor+sizeof(tag)<=src.size())std::memcpy(&tag,src.data()+cursor,sizeof(tag));
            if(tag!=0x424c4f44)return;
        }
        if(w.arm.active){
            blood(w.arm.fluid,Forearm::grid(),1,w.arm.blood,0);
            if constexpr(reading)w.arm.openings();
        }else{
            auto& b=w.body;
            blood(b.fluid,anatomy::circulation(),anatomy::Parts,b.blood,b.internal);
            if constexpr(reading)b.openings();
            circulation(b);
            bool fitted=!b.physics.segments.empty();
            (*this)(b.vascular,fitted,b.physics.falling);
            check(!b.physics.falling||fitted);
            if constexpr(reading)if(fitted)b.physics.fit();
            for(auto& part:b.physics.segments){
                pose(part.offset);
                auto& m=part.motion;
                (*this)(m.velocity,m.omega,m.quiet);
                check(simd_length(part.offset.origin)<(b.physics.falling?1.f:.051f)&&simd_length(m.omega)<1000&&simd_length(m.velocity)<250);
            }
        }
    }
    void human(anatomy::Human& body){
        using namespace anatomy;
        expect(0x424f4459);expect(1);
        body.active=true;
        (*this)(body.practice,body.inspect,body.inside,body.target,body.orbit,body.zoom,
                body.view.p,body.view.yaw,body.view.pitch,body.view.fov,body.stride,body.moving,
                body.crouch,body.reach,body.breath,body.blood,body.internal,body.effort,
                body.lastPart,body.lastTissue,body.priority);
        check(body.target>=0&&body.target<targetCount&&body.zoom>=.30f&&body.zoom<=1.4f);
        check(body.lastPart>=-1&&body.lastPart<Parts&&body.lastTissue>=Air&&body.lastTissue<Tissues);
        check(body.priority>=-1&&body.priority<=5&&body.view.fov>15&&body.view.fov<145);
        for(float f:{body.blood,body.internal,body.breath,body.reach,body.crouch,body.moving,body.effort})
            check(f>=0&&f<=1);
        check(body.blood+body.internal<=1.001f);
        for(auto& frame:body.pose)pose(frame);
        if constexpr(reading)body.previous=body.pose;
        int n=int(body.wounds.size());
        scalar(n);check(n>=0&&n<=4000000);
        if constexpr(reading){
            int previous=-1;
            while(n--){
                int id;float loss;
                (*this)(id,loss);
                check(id>previous&&(id>>24)<Parts&&loss>0&&loss<=1);
                auto tissue=sections()[id>>24].at(Human::site(id));
                check(tissue!=Air);body.damage(id,tissue,loss);
                previous=id;
            }
        }else for(auto [id,loss]:body.wounds)(*this)(id,loss);
    }
    void life(World& w){
        auto& a=w.actions;
        auto& s=w.survival;
        auto& bow=a.bow;
        expect(itemCount);
        Stock cargo=s.inv.stock();
        stock(cargo);
        if constexpr(reading){
            check(s.inv.stock().empty()&&Inventory::fits(cargo)&&appendStock(s.inv.carried,cargo));
        }
        auto object=s.inv.hauled();
        bool hauling=bool(object);
        scalar(hauling);
        if(hauling){
            specimen(object);
            if constexpr(reading)check(s.inv.haul(object));
            auto& h=a.haul;
            (*this)(h.id,h.last,h.grip);
            pose(h.pose);
            check(h.id==object->id&&fabsf(h.grip)<object->length);
        }
        if(version>=15){
            (*this)(a.quarter,a.estimates);check(a.quarter>=0&&a.quarter<4);
        }
        (*this)(a.held,bow.shots);
        uint8_t how=uint8_t(a.motion);
        (*this)(how,a.grip);check(how<=uint8_t(Motion::Draw));a.motion=Motion(how);
        check((slotFor(a.held)>=0||a.motion!=Motion::Standard)&&(!validItem(a.held)||s.inv.has(a.held)));
        if(w.tool.primitive){
            auto tool=s.inv.find(a.held);
            check(tool&&(a.motion==Motion::Scoop||a.held==Item::Spade)&&w.tool.equipped);
            w.tool.fit(tool);
            check(w.tool.load.volume()<=w.tool.capacity);
        }
        stock(bow.outside);
        for(auto& obj:bow.outside)check(Archery::canShoot(*obj));
        check(bow.shots>=0&&bow.shots<=1000000&&int(bow.outside.size())<=bow.shots);
        list(bow.shafts,5000,[&](Shaft& sh){
            uint8_t kind=uint8_t(sh.impact);
            (*this)(sh.point,sh.velocity,kind,sh.time,sh.drag);
            specimen(sh.object);
            check(Archery::canShoot(*sh.object)&&sh.drag>0&&sh.drag<.1f);
            check(kind<=uint8_t(w.body.active?Impact::Person:w.arm.active?Impact::Arm:Impact::Basket)&&sh.time>=0&&sh.time<=8.1f);
            check(simd_length(sh.point)<1000.f&&simd_length(sh.velocity)<500.f);
            sh.impact=Impact(kind);
            if(sh.impact==Impact::Person){
                (*this)(sh.part,sh.anchor,sh.axis);
                check(sh.part>=0&&sh.part<anatomy::Parts&&!w.body.wounds.empty());
                auto& f=w.body.pose[sh.part];
                check(!simd_any(simd_abs(sh.anchor)>anatomy::sections()[sh.part].bounds+.008f));
                check(fabsf(simd_length(sh.axis)-1)<.002f&&simd_distance(sh.point,f.point(sh.anchor))<.0001f);
                check(simd_distance(sh.velocity,f.direction(sh.axis))<.0001f);
            }
            if(sh.impact==Impact::Arm){
                check(w.arm.active);
                (*this)(sh.anchor,sh.axis);
                check(!w.arm.cuts.empty()&&fabsf(sh.anchor.y)<.155f&&simd_length(sh.anchor.xz)<.066f);
                check(fabsf(simd_length(sh.axis)-1)<.002f&&simd_distance(sh.point,w.arm.pose.point(sh.anchor))<.0001f);
                check(simd_distance(sh.velocity,w.arm.pose.direction(sh.axis))<.0001f);
            }
        });
        a.airborne.archive(*this,reading);
        woods(w);
        list(s.nodes,12000,[&](Resource& r){
            (*this)(r.p,r.tool,r.seed,r.dropped,r.axis);
            bool implicit=false;
            if(generated){
                auto k=size_t(&r-s.nodes.data());
                if constexpr(!reading)implicit=s.untouched(k);
                value(implicit);
                value(r.posed);
                if(r.posed){
                    check(r.dropped&&!implicit);
                    pose(r.settled);
                }
                if(implicit){
                    check(s.untouched(k));
                    for(auto& obj:r.objects)check(held.insert(obj->id).second);
                }
            }
            if(!implicit)stock(r.objects);
            for(auto& obj:r.objects)check(obj->item==r.item());
            check(r.tool==Item::Count||r.tool==Item::Pick);
            check(simd_length(r.p)<(generated?500:200)&&simd_length(r.axis)<1.01f);
        });
        auto plans=w.housing.plans();
        list(plans,100,[&](HousePlan& p){
            (*this)(p.center,p.level,p.angle,p.roof,p.gable);
            for(int i=0;i<4;i++){
                uint8_t part=uint8_t(p.panels[i]);
                (*this)(p.ground[i],part,p.open[i]);
                check(part<=uint8_t(HousePart::Roof));p.panels[i]=HousePart(part);
            }
            for(auto& group:p.stock)stock(group,128);
            [&]<class P>(P& plan){
                if constexpr(requires{plan.lost;})for(auto& mask:plan.lost)scalar(mask);
            }(p);
        });
        w.housing.structure.archive(*this,reading);
        if constexpr(reading){check(w.housing.restore(w,plans));w.housing.restoreFrame();}
        auto& note=w.notebook;
        auto step=[&](work::Step& s){
            auto op=uint8_t(s.op);
            scalar(op);s.op=work::Op(op);
            for(auto* r:{&s.target,&s.tool}){
                (*this)(r->kind,r->length,r->diameter,r->tolerance,r->sharp,r->from);
                if(version>=16)scalar(r->substance);
            }
            (*this)(s.at,s.angles,s.grip,s.effort,s.goal,s.side,s.strands);
            check(s.op!=work::Op::Include);
        };
        auto& job=note.job;
        int n=0;
        list(job.steps,1024,[&](work::Step& s){step(s);check(s.valid(n++));});
        list(job.done,job.steps.size(),[&](uint64_t& id){scalar(id);});
        (*this)(job.target,job.tool,job.site,job.anchored);
        list(note.history,512,[&](work::Record& r){
            step(r.step);check(r.step.valid(1024));(*this)(r.a,r.b,r.out);
            list(r.supplies,256,[&](uint64_t& id){scalar(id);check(id!=0);});
        });
        [&]<class H>(H& h){
            if constexpr(requires{h.archive(*this,reading);})check(h.archive(*this,reading));
        }(w.housing);
        list(w.storage.baskets,512,[&](Basket& b){
            (*this)(b.p,b.yaw);
            stock(b.frame,128);stock(b.contents);
        });
        for(auto id:parents)check(!held.contains(id));
        if constexpr(reading){
            check(w.storage.restore(w));
            s.restore(w);
            w.updateCover();
        }
    }
    void motion(World& w){
        // Save transient motion that would otherwise visibly jump in a
        // restored view. Input latches (mouse buttons and keys) are released.
        auto& f=w.wildlife;
        if constexpr(reading)f.init(w);
        (*this)(f.time,f.remainder,f.r.seed);
        check(f.time>=0&&std::abs(f.remainder)<.02);
        for(auto& b:f.bugs){
            (*this)(b.p,b.v,b.heading,b.wait,b.fade,b.site);
            check(b.site>=-1&&b.site<int(f.sites.size()));
        }
        auto& a=w.actions;
        (*this)(a.remainder,a.swing,a.hit,a.impactPhase,a.bow.recoil);
        check(std::abs(a.remainder)<.02&&a.swing>=0&&a.swing<=1&&a.bow.recoil>=0&&a.bow.recoil<=1.f);
        check(a.impactPhase>=0&&a.impactPhase<=1);
        if(a.swing>0)for(auto* e:{&a.previousEye,&a.impactEye}){
            (*this)(e->p,e->yaw,e->pitch,e->fov);
            check(simd_length(e->p)<500&&fabsf(e->pitch)<1.58f&&e->fov>15&&e->fov<145);
        }
        if constexpr(reading)a.mount(w);
        if constexpr(reading){
            a.bow.bed=w.bed.revision;
            a.bow.nodes=w.survival.revision;
            a.bow.trees=w.forest.revision;
            a.bow.structure=w.housing.revision;
            a.bow.baskets=w.storage.revision;
        }
    }
    void pockets(World& w){
        // Earlier v12 landscapes end immediately after motion.
        if constexpr(reading)if(version<15&&cursor+sizeof(int)==src.size())return;
        expect(0x534c4f54);
        auto& inv=w.survival.inv;
        if constexpr(!reading){
            inv.arrange();
            for(auto& b:w.storage.baskets)b.pockets.sync(b.contents);
        }
        auto layout=[&](Pockets& p,const Stock& stock,ArtifactRef hauled={}){
            list(p.slots,8192,[&](uint64_t& id){scalar(id);});
            if constexpr(reading){
                auto copy=p;
                copy.sync(stock,hauled);
                check(copy.slots==p.slots);
            }
            bool basket=&p!=&inv.pockets;
            if(version<15)return;
            if constexpr(!reading)check(p.packing.reconcile(stock,basket));
            auto& pack=p.packing;
            if constexpr(reading){
                pack=PackingLayout::emptyFor(stock,basket);
                for(size_t i=0;i<stock.size();i++){
                    uint64_t id=0;int at=0,turn=0;
                    (*this)(id,at,turn);
                    auto found=std::find_if(stock.begin(),stock.end(),[&](auto& a){return a->id==id;});
                    check(found!=stock.end()&&!pack.find(id)&&turn>=0&&turn<=3&&(!basket||at>=0));
                    auto& a=**found;
                    if(!basket)check((at==PackingLayout::worn)==(a.item==Item::Pack));
                    PackingLayout::Entry row{id,at,turn,PackingLayout::project(a,turn),a.item};
                    check(pack.fits(row));pack.entries.push_back(std::move(row));
                }
            }else for(auto& row:pack.entries)(*this)(row.id,row.at,row.turn);
        };
        layout(inv.pockets,inv.stock(),inv.hauled());
        std::unordered_set<uint64_t> seen;
        for(auto& id:inv.shortcuts){
            scalar(id);
            check(!id||(inv.find(id)&&inv.find(id)!=inv.hauled()&&seen.insert(id).second));
        }
        for(auto& b:w.storage.baskets)layout(b.pockets,b.contents);
    }
    // Old layouts had unlimited pages. Spill only objects which cannot
    // physically fit, preserving their identities, order and material.
    void migratePacks(World& w,Eye eye){
        auto& s=w.survival;
        auto& bag=s.inv;
        auto restore=[&](Pockets& p,Stock& stock,V3 at,bool basket){
            auto pack=PackingLayout::emptyFor(stock,basket);
            Stock keep,excess;
            for(auto& a:stock)(pack.place(*a,basket)?keep:excess).push_back(a);
            stock=std::move(keep);p.packing=std::move(pack);
            for(auto& a:excess)check(s.drop(at,a)>=0);
        };
        restore(bag.pockets,bag.carried,eye.p,false);
        bag.arrange();
        for(auto& b:w.storage.baskets){
            restore(b.pockets,b.contents,b.p,true);
            b.pockets.sync(b.contents);
        }
        check(w.storage.restore(w));
        s.restore(w);
    }
    void projects(Industry& shop){
        if(version<16)return;
        expect(0x464f5247);
        auto& h=shop.hearth;auto& c=shop.cart;
        auto site=[&](auto& s){
            (*this)(s.p,s.yaw);
            check(simd_length(s.p)<1.e6f);
            stock(s.parts,s.bill.size());
            for(size_t i=0;i<s.parts.size();i++)check(s.accepts(i,*s.parts[i]));
        };
        site(h);site(c);
        (*this)(shop.cooling,h.fuel,h.exhaust,h.heat,h.air,h.soak,h.elapsed,h.lit,c.hitched,c.spin[0],c.spin[1]);
        check(shop.cooling>=0&&shop.cooling<1&&h.fuel>=0&&h.fuel<100000000&&h.exhaust>=0&&h.exhaust<1000000000000LL);
        check(h.heat>=20&&h.heat<=1310&&h.air>=0&&h.air<=1&&h.soak>=0&&h.soak<=3&&h.elapsed>=0&&h.elapsed<.05f);
        stock(h.charge,128);stock(c.cargo,64);
        check(h.complete()||(!h.lit&&!h.fuel&&h.charge.empty()));
        check(c.complete()||(!c.hitched&&c.cargo.empty()));
        check(stockMilligrams(c.cargo)<=1000LL*c.limit());
        if(h.reheating())check(h.charge.size()==1);
        else for(auto& obj:h.charge)check(obj->matter.ore>0);
        for(auto id:parents)check(!held.contains(id));
    }
    void homesite(Home& home){
        // Only marked sites extend a landscape. Older files end after
        // motion or pockets, and both still load with an unmarked site.
        if constexpr(reading){if(cursor+sizeof(int)==src.size())return;}
        else if(!home.marked())return;
        expect(0x484f4d45);
        auto& p=home.site;
        (*this)(p.center,p.angle,home.front,home.angle,home.speed,home.turns);
        check(home.front>=0&&home.front<4&&(generated?WorldSpec::inside(p.center):(fabsf(p.center.x)<=17.75f&&p.center.y>=-1.45f&&p.center.y<=21.75f)));
        check(home.angle>=0&&home.angle<tau&&home.speed>=0&&home.speed<100&&home.turns>=0);
        stock(home.spindle,7);stock(home.feed,8);stock(home.supplies,128);
        check(home.spindle.size()==7&&home.feed.size()%2==0);
        for(int k=0;k<7;k++){
            auto& obj=*home.spindle[k];
            check(obj.item==(k<3?Item::Stick:Item::Fibre)&&Home::framePiece(obj));
        }
        for(auto& a:home.feed)check(a->item==Item::Fibre&&Home::framePiece(*a));
        check(home.feed.empty()?home.turns==0:home.turns<home.required());
        for(auto& a:home.supplies)check(houseFits(HousePart::Deck,*a));
        for(auto id:parents)check(!held.contains(id));
    }
    void water(World& w){
        auto& f=w.water;
        if constexpr(reading)f.banks(w.bed);
        expect(0x464c4f57);
        (*this)(f.remainder,f.initial,f.incoming,f.outgoing);
        check(f.initial>=0&&f.incoming>=0&&f.outgoing>=0&&std::abs(f.remainder)<WaterSystem::tick+.000001);
        for(int i=0;i<WaterSystem::count;i++){
            auto& c=f.cells[i];(*this)(c.depth,c.qx,c.qz);
            check(c.depth>=0&&c.depth<1000&&std::max(fabsf(c.qx),fabsf(c.qz))<5000);
            check((i%WaterSystem::n!=WaterSystem::n-1||!c.qx)&&(i<WaterSystem::count-WaterSystem::n||!c.qz));
        }
        if constexpr(reading)f.refresh();
        check(f.conserved());
    }
    void scene(World& w,Eye& eye,float& clock){
        generated=bool(w.terrain);
        if(generated){
            expect(generatedMagic);expect(WorldSpec::revision);
            auto seed=w.terrain->seed;scalar(seed);check(seed==w.terrain->seed);
        }
        expect(0x5357424d); // SWBM
        if constexpr(!reading)if(w.arm.active&&version<15)version=14;
        scalar(version);
        check(version>=12&&version<=17);
        expect(int(lroundf(WoodGrid{}.pitch*1.e6f)));
        expect(int(lroundf(mineral::pitch*1.e6f)));
        expect(w.scene);expect(w.island);expect(int(w.style));expect(w.study);
        (*this)(eye.p,eye.yaw,eye.pitch,eye.fov,clock);
        check(simd_length(eye.p)<500&&fabsf(eye.pitch)<=1.58f&&eye.fov>15&&eye.fov<145&&clock>=0);
        if(version>=15)value(w.arm.active);
        if(version==14||w.arm.active)forearm(w.arm);
        // Optional BODY record before the soil count. The tag is larger
        // than either world's maximum possible number of modified sites.
        if constexpr(reading){
            int tag=0;
            if(cursor+sizeof(tag)<=src.size())std::memcpy(&tag,src.data()+cursor,sizeof(tag));
            if(tag==0x424f4459){check(!w.arm.active);human(w.body);}
        }else if(w.body.active)human(w.body);
        if(w.body.active||w.arm.active)physiology(w);
        soil(w);if(generated)water(w);minerals(w);meadow(w);life(w);motion(w);pockets(w);projects(w.industry);homesite(w.home);
        if constexpr(reading)if(version<15)migratePacks(w,eye);
        expect(0x53574245);
        if constexpr(reading)check(cursor==src.size());
    }
};

inline uint32_t checksum(std::span<const uint8_t> bytes){
    uint32_t v=2166136261u;
    for(auto b:bytes)v=(v^b)*16777619u;
    return v;
}
inline Bytes capture(World& w,Eye eye,float time){
    Archive<false> store;
    store.scene(w,eye,time);
    uint32_t sum=checksum(store.out);
    store.scalar(sum);
    check(store.out.size()<=maxSize);
    return std::move(store.out);
}
// Always read into an independently generated world. A bad file cannot
// partially replace the live world, camera or renderer buffers.
inline void resume(World& fresh,Eye& eye,float& time,const Bytes& bytes){
    check(bytes.size()>=8&&bytes.size()<=maxSize);
    auto body=std::span<const uint8_t>(bytes).first(bytes.size()-4);
    uint32_t sum;
    std::memcpy(&sum,bytes.data()+body.size(),4);
    check(sum==checksum(body));
    Archive<true> read{body};
    read.scene(fresh,eye,time);
}
inline Bytes load(const std::filesystem::path& path){
    std::ifstream stream(path,std::ios::binary|std::ios::ate);
    if(!stream)throw std::runtime_error("No save for this landscape");
    auto n=stream.tellg();
    check(n>0&&n<=std::streamoff(maxSize));
    Bytes data(static_cast<size_t>(n));
    stream.seekg(0);
    stream.read(reinterpret_cast<char*>(data.data()),n);
    if(!stream)throw std::runtime_error("Could not read save");
    return data;
}
inline void store(const std::filesystem::path& path,const Bytes& data){
    if(!path.parent_path().empty())std::filesystem::create_directories(path.parent_path());
    auto temp=path;
    temp+=".new";
    std::ofstream stream(temp,std::ios::binary|std::ios::trunc);
    stream.write(reinterpret_cast<const char*>(data.data()),std::streamsize(data.size()));
    stream.close();
    if(!stream)throw std::runtime_error("Could not write save");
    std::filesystem::rename(temp,path);
}
}
