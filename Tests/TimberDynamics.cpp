#include "TimberDynamics.hpp"
#include "WoodAtoms.hpp"
#include "Plants.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;
using Frame=shaping::Frame;
struct Ground {
    V2 slope{};
    float level=0;
    float ground(float x,float z) const {return level+slope.x*x+slope.y*z;}
};

static void near(float a,float b,float eps=.00005f) {
    assert(std::isfinite(a)&&fabsf(a-b)<=eps);
}
static void near(V3 a,V3 b,float eps=.00005f) {
    assert(treeparts::finite(a)&&simd_distance(a,b)<=eps);
}
static void basis(const Frame& f) {
    near(simd_length(f.x),1);
    near(simd_length(f.y),1);
    near(cross(f.x,f.y),f.z);
}
static Mesh straight(V3 base,float length,float radius) {
    Mesh m;
    treeparts::record(m,457);
    treeparts::rod(m,-1,TreeRole::Trunk,base,base+Y*length,radius,radius,8,0x745739);
    return m;
}
static void inertia() {
    Mesh m=straight(V3{12,1,-7},2,.10f);
    TimberDynamics b;
    assert(!b.fit(Mesh{})&&b.fit(m));
    float mass=.001f*m.limbs[0].grams;
    near(b.localCenter,V3{12,2,-7});
    near(b.mass,mass);
    // The transverse second moment of a regular octagon differs from a disk.
    float second=.01f*(2.f+cosf(tau/8))/12.f;
    float along=mass*(2*second),across=mass*(second+1.f/3);
    Frame f=shaping::along(V3{2,.75f,4},V3{.3f,.7f,.48f});
    near(b.inertia(f,f.x),f.x*across);
    near(b.inertia(f,f.y),f.y*along);
    near(b.about(f,b.center(f)-f.y,f.z),across+mass);
    V3 point=b.center(f),j={.38f,-1.51f,3.25f};
    b.impulse(f,point,j);
    near(b.velocity,j/mass);
    near(b.omega,V3{});
    auto at=point+f.y*.86f;
    b.impulse(f,at,j);
    near(b.inertia(f,b.omega),cross(at-point,j));
    near(b.velocityAt(f,at),b.velocity+cross(b.omega,at-point));

    // Check the face integral independently against the intact taper.
    auto& l=m.limbs[0];
    l.netVolume=treeparts::volume(l);
    assert(b.fit(m));
    near(b.inertia(f,f.y),f.y*along);
    near(b.inertia(f,f.z),f.z*across);
    near(b.localCenter,V3{12,2,-7});
    Mesh chip;
    chip.block(V3{2,4,6},V3{.02f,.04f,.03f},0xbd9b62,Timber);
    assert(!b.fit(chip)&&b.fit(chip,82));
    near(b.localCenter,V3{2,4,6});
    near(b.inertia({},X),X*(.082f*(sq(.04f)+sq(.03f))/3.f),1.e-8f);
}

// Remove an actual wedge and compare its volume moment with that of the
// surviving limb. A fitted body must not regain the displaced material.
static void notch() {
    auto m=straight(V3{1,.25f,4},.82f,.083f);
    auto grid=wood::lattice(m,0);
    TimberDynamics before,after;
    assert(before.fit(m));
    float volume=treeparts::volume(m.limbs[0]);
    std::vector<int> removed;
    for (int i=0;i<int(grid.state.size());i++) if (grid.solid(i)) {
        auto q=grid.center(i)-before.localCenter;
        if (q.x>.022f+fabsf(q.y)*.48f&&grid.erase(i)) removed.push_back(i);
    }
    std::vector<Mesh> chips;
    assert(!removed.empty()&&kerf::bite(m,0,grid,removed,chips));
    auto& l=m.limbs[0];
    l.grams=uint32_t(lroundf(l.grams*l.netVolume/volume));
    assert(after.fit(m)&&after.mass<before.mass&&after.localCenter.x<before.localCenter.x);
    V3 moment=(after.localCenter-before.localCenter)*l.netVolume;
    float measured=l.netVolume;
    for (const auto& chip:chips) {
        float v=kerf::volume(chip);
        moment+=(kerf::center(chip)-before.localCenter)*v;
        measured+=v;
    }
    near(measured,volume,2.e-6f);
    near(moment/volume,V3{},.0001f);
    Frame pose{};
    pose.origin=V3{0,1,0};
    Ground terrain{{.021f,.072f}};
    assert(after.clearance(terrain,pose)>.4f);
    after.impulse(pose,pose.point(l.b),X*(after.mass*.9f));
    bool asleep=false;
    for (int i=0;i<1200&&!asleep;i++) asleep=after.step(terrain,pose,1.f/120);
    assert(asleep&&fabsf(after.clearance(terrain,pose))<.0025f);
}

static void hinge() {
    Ground level;
    for (float side:{1.f,-1.f}) {
        V3 origin{4,.72f,2};
        auto m=straight(origin,3,.11f);
        treeparts::rod(m,0,TreeRole::Branch,origin+2*Y,origin+2*Y+side*X*1.32f,.137f,.08f,7,0x735833);
        TimberDynamics b;
        assert(b.fit(m));
        Frame f{};
        TimberTether t{origin,origin,-Z};
        V3 arm=b.center(f)-origin;
        float torque=simd_dot(t.axis,cross(arm,-9.81f*Y*b.mass));
        float inertia=b.about(f,origin,t.axis),dt=1.f/240;
        assert(torque*side>0);
        auto trial=b;
        auto constrained=f;
        t.limit=.25f*fabsf(torque);
        t.stiffness=100.f*fabsf(torque);
        t.angle=side*.01f;
        assert(!trial.step(level,constrained,dt,&t));
        near(simd_dot(trial.omega,t.axis),.75f*torque/inertia*dt);
        near(constrained.point(t.local),t.anchor);
        assert(treeparts::finite(trial.reaction)&&treeparts::finite(trial.moment));
        t.stiffness=0;t.angle=0;
        assert(!b.step(level,f,dt,&t));
        near(simd_dot(b.omega,t.axis),torque/inertia*dt);
        near(b.angleChange,.5f*torque/inertia*dt*dt);
        assert(b.angleChange*side>0);
        for (int i=0;i<600;i++) {
            t.angle+=b.angleChange;
            b.step(level,f,dt,&t);
            near(f.point(t.local),t.anchor);
        }
        assert(fabsf(t.angle)>1.f);
        assert(b.clearance(level,f)>-.003f);
    }
}

static void flight() {
    Ground air{{},-1000};
    RNG r{325};
    Mesh tree;
    treeparts::record(tree,9);
    pine(tree,r,V3{4,1,8},5.f,0x315127,2);
    TimberDynamics b;
    assert(b.fit(tree));
    Frame f=shaping::along(V3{2,7,-3},V3{-1,2,-1});
    V3 start=b.center(f);
    b.velocity=V3{2,.6f,-1};
    b.omega=V3{.24f,.3f,-.4f};
    V3 speed=b.velocity,angular=b.inertia(f,b.omega);
    float energy=simd_dot(angular,b.omega);
    for (int k=0;k<120;k++) assert(!b.step(air,f,1.f/120));
    basis(f);
    near(b.velocity,speed-Y*9.81f,.0002f);
    near(b.center(f),start+speed-Y*4.905f,.0005f);
    near(b.inertia(f,b.omega),angular,.001f*simd_length(angular));
    near(simd_dot(b.inertia(f,b.omega),b.omega),energy,.001f*energy);
    // Exercise the angular subdivisions on a deliberately asymmetric body.
    // A light released twig can spin far faster than the trunk it came off.
    b.omega=V3{1220,-714,638};
    angular=b.inertia(f,b.omega);
    energy=simd_dot(angular,b.omega);
    for (int k=0;k<36;k++) assert(!b.step(air,f,1.f/120));
    basis(f);
    near(b.inertia(f,b.omega),angular,.001f*simd_length(angular));
    near(simd_dot(b.inertia(f,b.omega),b.omega),energy,.001f*energy);
}

static void slenderBranches() {
    Ground air{{},-1000};
    RNG r{361};
    for (int trial=0;trial<48;trial++) {
        Mesh m;
        treeparts::record(m,trial+78);
        V3 axis=unit(radial(r.f()*tau)+Y*r.range(-1,1));
        V3 a=V3{4,3,-2};
        treeparts::rod(m,-1,TreeRole::Branch,a,a+axis*3.f,.03f,.015f,6,0x7f5b30);
        TimberDynamics b;
        assert(b.fit(m));
        Frame pose=shaping::along({},unit(radial(r.f()*tau)+Y*r.range(-1,1)));
        b.omega=(radial(r.f()*tau)+Y*r.range(-1,1))*r.range(12,19);
        V3 angular=b.inertia(pose,b.omega);
        float energy=simd_dot(b.omega,angular);
        for (int k=0;k<120;k++) b.step(air,pose,1.f/120);
        near(b.inertia(pose,b.omega),angular,.0005f*simd_length(angular));
        near(simd_dot(b.omega,b.inertia(pose,b.omega)),energy,.0005f*energy);
        basis(pose);
    }
    // The same swing applied at the tip and at the centre adds at most
    // the available work. This includes the pre-existing motion.
    auto m=straight(V3{2,1,-4},.94f,.012f);
    for (float arm:{0.f,.45f}) for (float speed:{-6.f,0.f,6.f}) {
        TimberDynamics b;
        assert(b.fit(m));
        Frame pose=shaping::along({},unit(V3{.3f,.63f,.1f}));
        b.velocity=X*speed;b.omega=Z*speed;
        auto kinetic=[&]{
            return .5f*(b.mass*simd_length_squared(b.velocity)+simd_dot(b.omega,b.inertia(pose,b.omega)));
        };
        float old=kinetic();
        auto point=b.center(pose)+pose.y*arm;
        V3 j=b.boundedImpulse(pose,point,X*12,1.25f);
        assert(j.x>0&&j.x<12);
        near(kinetic()-old,1.25f,.0003f);
        near(b.boundedImpulse(pose,point,V3{},1.f),V3{});
        near(b.boundedImpulse(pose,point,Z*.001f,10.f),Z*.001f);
    }
}

struct Quarry:Ground {
    StoneContact stoneContact;
    struct {std::vector<V2> supports{V2{}};} bed;
    std::vector<V2> supportMask;
};

static void rocks() {
    Quarry site;
    Mesh mesh;
    mesh.block(V3{0,.5f,0},V3{1.2f,.5f,1.2f},0xa07861,Stone|(1u<<16));
    mesh.block(V3{0,3,0},V3{1,.2f,1},0xa07861,Timber);
    mesh.tri(V3{2,.4f,0},V3{4,.8f,0},V3{2,.4f,2},0xa58675,Stone);
    site.stoneContact.build(mesh);
    V3 n{};
    near(woodSupport(site,2.5f,.5f,&n),.5f);
    near(n,unit(V3{-.2f,1,0}));
    near(woodSupport(site,3.5f,1),0);
    near(woodSupport(site,0,0,&n),1);
    near(n,Y);
    near(woodSupport(site,1.205f,0),0);
    assert(nearStone(site,V3{1.205f,.91f,0},.05f));
    assert(!nearStone(site,V3{0,2,0},.45f));
    site.bed.supports[0]=V2{-.023f,.023f};
    near(woodSupport(site,0,0),.977f);
    site.supportMask={V2{0,2}};
    near(woodSupport(site,0,0),0);
    site.supportMask.clear();
    site.bed.supports[0]=V2{};

    auto m=straight(V3{0,-.69f,0},1.38f,.081f);
    TimberDynamics b;
    assert(b.fit(m));
    Frame pose=shaping::along(Y*2.f,X);
    auto drop=[&](bool rock){
        TimberStrike peak{};
        bool asleep=false;
        for (int i=0;i<900&&!asleep;i++) {
            asleep=b.step(site,pose,1.f/120);
            const auto& hit=rock?b.stoneHit:b.soilHit;
            if (hit.joules>peak.joules) peak=hit;
            assert((rock?b.soilHit:b.stoneHit).limb==-1);
        }
        assert(asleep&&peak.limb==0&&peak.joules>1&&peak.impulse>1);
        near(peak.normal,Y);
        near(peak.point.y,rock?1.f:0.f);
        near(simd_length(peak.local.xz),.081f);
        near(b.clearance(site,pose),0,.0005f);
        b.step(site,pose,0);
        assert(b.soilHit.limb<0&&b.stoneHit.limb<0);
        return peak.joules;
    };
    float first=drop(true);
    site.bed.supports[0]=V2{-.05f,.05f};
    near(woodSupport(site,0,0),0);
    assert(b.clearance(site,pose)>.99f);
    b.wake();
    float second=drop(false);

    // A tethered crown touching stone transmits a load back to the hinge.
    // Its material point remains anchored until the caller severs the ties.
    site.bed.supports[0]=V2{};
    auto trunk=straight({},1.f,.042f);
    assert(b.fit(trunk));
    pose=shaping::along(Y*1.25f,unit(X+Y*.12f));
    TimberTether tether{{},pose.origin,-Z};
    float contact=0;
    for (int i=0;i<300;i++) {
        b.step(site,pose,1.f/240,&tether);
        tether.angle+=b.angleChange;
        if (b.stoneHit.joules>contact) {
            contact=b.stoneHit.joules;
            assert(simd_length(b.reaction)>0&&b.stoneHit.limb==0);
        }
        near(pose.point(tether.local),tether.anchor);
    }
    assert(contact>1&&fabsf(b.clearance(site,pose))<.001f);
    std::printf("  timber transferred %.2f J to stone, %.2f J to soil, tethered strike %.2f J\n",
                first,second,contact);
}

static void boulderStress() {
    RNG r{279318};
    Quarry site;
    float worst=0;
    int impacts=0;
    for (int i=0;i<72;i++) {
        Mesh rock;
        float rise=r.range(.16f,1.2f);
        rock.stone(r,-Y*.12f*rise,V3{1,r.range(.58f,1.35f),r.range(.66f,1.2f)}*rise,0xbaa580,7);
        site.stoneContact.build(rock);
        Mesh m;
        treeparts::record(m,17466+i);
        float length=r.range(.4f,3.2f),radius=r.range(.023f,.22f);
        treeparts::rod(m,-1,TreeRole::Trunk,-Y*(.5f*length),Y*(.5f*length),
                       radius,.8f*radius,9,0x775030);
        TimberDynamics body;
        assert(body.fit(m));
        Frame f=shaping::along(up(r.disk()*(rise*.45f),2.4f),
                               unit(radial(r.f()*tau)+Y*r.range(-.27f,.27f)));
        body.velocity=radial(r.f()*tau)*r.range(.04f,.58f);
        bool asleep=false,touched=false;
        for (int step=0;step<1200&&!asleep;step++) {
            asleep=body.step(site,f,1.f/120);
            if (body.stoneHit.joules>.1f) {
                touched=true;
                assert(body.stoneHit.limb==0&&treeparts::finite(body.stoneHit.point));
            }
        }
        impacts+=int(touched);
        assert(asleep);
        // Independent, dense barycentric sampling catches rock tips between
        // bark rings, including the interior of a long polygon side.
        for (size_t k=0;k<m.v.size();k+=3) {
            V3 a=f.point(shaping::xyz(m.v[k]));
            V3 u=f.point(shaping::xyz(m.v[k+1]))-a;
            V3 v=f.point(shaping::xyz(m.v[k+2]))-a;
            int n=std::max(1,int(ceilf(std::max(simd_length(u),simd_length(v))/.025f)));
            for (int j=0;j<=n;j++) for (int s=0;j+s<=n;s++) {
                V3 q=a+(u*float(j)+v*float(s))/float(n);
                worst=std::max(worst,woodSupport(site,q.x,q.z)-q.y);
            }
        }
    }
    assert(worst<.0015f&&impacts>60);
    std::printf("  72 boulder drops, %d direct impacts, %.3f mm worst face penetration\n",impacts,worst*1000);
}

static void drops() {
    RNG r{7616};
    float worst=0,settle=0;
    for (int i=0;i<36;i++) {
        Ground site{{r.range(-.135f,.135f),r.range(-.12f,.12f)}};
        Mesh stump,crown;
        treeparts::record(stump,100+i);
        V3 base=V3{2.6f,site.ground(2.6f,-3.1f),-3.1f};
        pine(stump,r,base,r.range(4.f,7.f),0x527931,2);
        auto& root=stump.limbs[0];
        auto cut=treeparts::cutAt(stump,0,(base.y+.79f-root.a.y)/(root.b.y-root.a.y));
        assert(treeparts::split(stump,cut,crown));
        auto original=crown.v.size();
        TimberDynamics body;
        assert(body.fit(crown));
        auto source=treeparts::frame(crown);
        near(body.mass,.001f*source.grams,.0001f);
        Frame pose{};
        TimberStump foot{base,cut.p,cut.radius};
        V3 d=unit(up(body.localCenter.xz-cut.p.xz,0.f));
        TimberTether tether{cut.p,cut.p,cross(Y,d)};
        body.impulse(pose,body.center(pose)+Y*.7f,d*(body.mass*.34f));
        for (int j=0;j<63;j++) {
            body.step(site,pose,1.f/120,&tether);
            tether.angle+=body.angleChange;
            near(pose.point(tether.local),tether.anchor);
        }
        bool landed=false;
        float total=0;
        int frame=0;
        for (;frame<1440&&!landed;frame++) {
            landed=body.step(site,pose,1.f/120,nullptr,&foot);
            total+=body.impactImpulse;
            basis(pose);
            assert(treeparts::finite(body.velocity)&&treeparts::finite(body.omega));
        }
        assert(landed&&total>0&&body.fitted()&&crown.v.size()==original);
        near(body.velocity,V3{});
        near(body.omega,V3{});
        float gap=fabsf(body.clearance(site,pose));
        assert(gap<.003f);
        worst=std::max(worst,gap);
        settle=std::max(settle,frame/120.f);
        site.level-=.14f;
        body.wake();
        assert(body.quiet==0&&!body.step(site,pose,1.f/120)&&body.velocity.y<0);
    }
    std::printf("  36 gravity-driven falls, maximum gap %.2f mm, longest free motion %.2f s\n",worst*1000,settle);
}
int main() {
    inertia();
    notch();
    hinge();
    flight();
    slenderBranches();
    rocks();
    boulderStress();
    drops();
}
