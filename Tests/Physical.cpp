#include "Interface.hpp"
#include "Archive.hpp"
#include "FieldRun.hpp"
#include <cassert>
using namespace sw;
using namespace sw::work;

static auto landscape(){
    auto p=std::make_unique<World>();
    p->style=BedStyle::Joined;p->build();return p;
}
static void checkpoint(World& w,Eye eye){
    auto bytes=archive::capture(w,eye,1);
    auto copy=landscape();float time=0;
    archive::resume(*copy,eye,time,bytes);
    assert(archive::capture(*copy,eye,time)==bytes);
}
static void packing(){
    using P=PackingLayout;
    auto piece=std::make_shared<Artifact>();
    piece->id=123;piece->item=Item::Assembly;piece->grams=200;
    piece->shape.block({},V3{.02f,.32f,.02f},0x654321,Timber);
    piece->shape.block(Y*.28f,V3{.21f,.044f,.034f},0x888888,Stone);
    Inventory bag;
    assert(bag.put(piece));
    auto& layout=bag.pockets.packing;
    auto first=*layout.find(piece->id);
    assert(first.shape.cells.size()<size_t(first.shape.w*first.shape.h));
    assert(layout.rotate(piece)&&layout.find(piece->id)->shape.w==first.shape.h);
    assert(!layout.move(piece,layout.rows*layout.cols-1,0));
    P stack;
    auto fibre=std::make_shared<Artifact>(*piece);
    fibre->item=Item::Fibre;fibre->diameter=.01f;fibre->length=.8f;
    for(int i=1;i<=34;i++){
        fibre->id=i;
        assert(stack.move(fibre,0,0));
    }
    assert(stack.occupied(0)==238&&stack.top(0)==34);
    fibre->id=35;
    assert(!stack.move(fibre,0,0)&&stack.occupied(0)==238);
    assert(stack.move(fibre,2,1));
}

static void outline(){
    auto w=std::make_unique<World>();
    // The entire first surface is narrower than the tool's contact patch.
    for(float width:{.004f,.10f}){
        w->props={};
        w->props.block(-Y*.01f,{width,.01f,width},0x888888,Stone);
        w->rockIndex.build(w->props);
        ImpactEstimate aim;
        aim.contact.surface=Impact::Rock;aim.contact.face=0;
        aim.contact.energy=2;aim.contact.normal=Y;aim.contact.point={};
        aim.along=X;aim.across=Z;aim.major=.02f;aim.minor=.01f;aim.spread=.025f;
        aim.project(*w);
        Mesh ink;aim.draw(ink);
        int solid=0,dashed=0;
        for(auto& v:ink.v){
            solid+=v.attrs==ContactLine;dashed+=v.attrs==DamageLine;
            assert(fabsf(v.x)<width+.002f&&fabsf(v.z)<width+.002f);
        }
        assert(solid>0);
        if(width>.05f)assert(dashed>0&&dashed<solid);
        else assert(!dashed);
    }
}

static ArtifactRef extractOre(World& w,ArtifactRef mount){
    auto& a=w.actions;
    assert(Interface::equip(w,mount));
    assert(a.turnFace(w)&&a.quarter==1);
    auto& s=w.survival;
    for(int turn=0;turn<4;turn++){
        for(int id=0;id<int(s.nodes.size());id++){
            auto& n=s.nodes[id];
            if(!s.active(id)||!validItem(n.tool)||!n.objects[0]->matter.ore)continue;
            for(int i=0;i<16;i++){
                V2 p=n.p.xz+radial(i*sw::pi/8).xz*.62f;
                Eye eye{up(p,w.floor(p)+1.13f)};
                eye.lookAt(s.focus(id));
                auto estimate=ImpactEstimate::predict(w,eye);
                auto& hit=estimate.contact;
                if(hit.surface!=Impact::Source||hit.source!=id)continue;
                auto obj=s.contact(id,hit.face).object;
                EdgeContact load(a.edge,hit,a.held);
                if(!obj||load.normal<obj->grams*.006f||load.pressure<=1.5e6f)continue;
                auto before=archive::capture(w,eye,1);
                auto forecast=ImpactEstimate::predict(w,eye);
                Mesh lines;forecast.draw(lines);
                assert(!lines.v.empty()&&lines.v.front().attrs==ContactLine);
                assert(archive::capture(w,eye,1)==before);
                assert(a.use(w,eye));a.releaseUse(w,eye);
                for(int j=0;j<68;j++)w.step(eye,1./120.);
                if(auto piece=s.inv.find(obj->id)){
                    assert(piece->matter.ore==obj->matter.ore);
                    assert(a.equip(w,Item::Count));
                    return piece;
                }
            }
        }
        assert(a.turnFace(w));
    }
    assert(false&&"No reachable ore contact");return {};
}

static void industry(){
    auto ptr=landscape();auto& w=*ptr;
    FieldRun route(w);route.start();
    auto& bag=w.survival.inv;
    auto eye=route.buildingView();
    Interface ui;auto book=starters();ui.bench.book=&book;ui.show(w);
    auto stones=bag.of(Item::Stone);
    ui.combine(w,stones.back(),stones.front());
    assert(ui.bench.cursor.op==Op::Strike&&ui.bench.b==stones.back()->id);
    ui.apply(w,eye,false);
    auto edge=bag.find(ui.bench.a);
    assert(edge&&edge!=stones.front());
    auto fibres=bag.of(Item::Fibre);
    ui.combine(w,fibres[1],fibres[0]);ui.apply(w,eye,false);
    assert(bag.has(Item::Cord));
    auto handle=bag.find(Item::Stick);
    ui.combine(w,handle,edge);ui.apply(w,eye,false);
    auto mount=bag.find(ui.bench.a);
    assert(mount&&mount->item==Item::Assembly&&mount->parts[1]==edge);
    ui.close();
    auto ore=extractOre(w,mount);
    checkpoint(w,eye);
    auto& shop=w.industry;
    auto& hearth=shop.hearth;
    auto& cart=shop.cart;
    route.collect(Item::Stone,5);route.craft(Item::Cord);
    auto oldMass=stockMilligrams(bag.stock());
    auto fit=[&](bool wagon,ArtifactRef obj){
        auto message=shop.act(w,eye,wagon,0,obj);
        if(!message.starts_with("Fitted"))fprintf(stderr,"%s\n",message.c_str());
        assert(!bag.find(obj->id));
    };
    for(auto kind:Bloomery::bill){
        auto parts=bag.of(kind);
        auto it=std::find_if(parts.begin(),parts.end(),[&](auto& a){
            return !a->matter.ore&&hearth.accepts(hearth.parts.size(),*a);
        });
        assert(it!=parts.end());fit(false,*it);
    }
    assert(hearth.complete());
    assert(hearth.feed(bag,ore));
    assert(!hearth.pump());
    assert(hearth.charWood(bag,bag.find(Item::Stick)));
    for(int i=0;i<30&&!hearth.ready();i++)assert(hearth.pump());
    assert(hearth.ready());
    checkpoint(w,eye);
    assert(hearth.tap(bag));
    assert(oldMass==stockMilligrams(bag.stock())+stockMilligrams(hearth.parts)+hearth.fuel+hearth.exhaust);
    auto iron=bag.find(Item::Stone);
    assert(iron->matter.iron==ore->matter.ore*63/100);
    ArtifactRef stone;
    for(auto& a:bag.of(Item::Stone))if(!a->matter.slag&&!a->matter.iron&&(!stone||stone->grams<a->grams))stone=a;
    assert(stone);
    auto volume=shaping::volumeEstimate(iron->shape);
    for(auto op:{Op::Strike,Op::Split,Op::Scrape,Op::Grind}){
        Step step{op};step.at=Z*.45f;step.effort=32;
        auto action=perform(w,eye,step,iron->id,stone->id);
        if(!action.complete)fprintf(stderr,"Forging %s failed %s\n",forgingVerb(op),action.message.c_str());
        assert(action.complete&&action.id!=iron->id);
        auto result=bag.find(action.id);
        assert(result->matter.temperature<iron->matter.temperature&&result->milligrams()==iron->milligrams());
        assert(fabs(shaping::volumeEstimate(result->shape)/volume-1)<.001);
        iron=result;
    }
    auto plan=w.notebook.learn(iron->id);
    assert(plan.size()==4&&!plan.front().target.fits(*stone));
    checkpoint(w,eye);
    shop.advance(w,eye,100);
    assert(!shape(bag.find(iron->id),stone,Step{Op::Strike}));
    route.collect(Item::Stick,4);route.collect(Item::Fibre,4);route.craft(Item::Cord,2);
    eye.yaw=sw::pi*.5f;
    for(auto kind:Cart::bill)fit(true,bag.find(kind));
    assert(hearth.feed(bag,bag.find(iron->id)));
    for(int i=0;i<30&&!hearth.ready();i++)assert(hearth.pump());
    assert(hearth.tap(bag));
    float hot=bag.find(iron->id)->matter.temperature;
    assert(hot>=850&&cart.complete()&&cart.load(bag,bag.find(iron->id)));
    shop.advance(w,eye,1);
    assert(cart.cargo.back()->matter.temperature==hot-8);
    cart.hitched=true;
    for(int i=0;i<10;i++)cart.move(w,eye,.05f);
    assert(cart.spin[0]&&cart.spin[1]);
    checkpoint(w,eye);
}
int main(){
    packing();outline();industry();
    puts("Physical pack, aimed extraction, bloomery, ironwork, cart and reload passed.");
}
