#include "Mesh.hpp"
#include "Landscape.hpp"
#include "Tessellation.hpp"
#include <cstdio>
using namespace sw;
static uint64_t h;
static void put(uint32_t b){h=(h^b)*1099511628211ull;}
static void put(int b){put(uint32_t(b));}
static void put(float f){uint32_t b;memcpy(&b,&f,4);put(b);}
static void put(const Mesh& m){for(auto& v:m.v){put(v.x);put(v.y);put(v.z);put(v.albedo);put(v.normal);put(v.attrs);}}
static void begin(){h=1469598103934665603ull;}
static void done(const char* n){printf("%s %016llx\n",n,h);begin();}
int main(){
 begin();
 for(uint64_t seed:{7ull,12ull,99ull,123456789012345ull,3ull,4ull,5ull}){WorldGenerator g(seed);g.generate();
  for(float e:g.elevation)put(e);RNG r{9};
  for(int i=0;i<20000;i++){V2 p{r.range(-130,130),r.range(-130,130)};float y=g.height(p);put(y);put(g.tint(p,y));put(g.moisture(p,y));put(g.stratum(p,y));put(WorldSpec::siteAt(p));}
  done("generator");}
 for(int s=0;s<3;s++){Landscape l;l.scene=s;RNG r{9};for(int i=0;i<50000;i++){float x=r.range(-30,30),z=r.range(-30,30),y=l.height(x,z);put(y);put(l.tint(x,z,y));}done("landscape");}
 {Mesh m;RNG r{5};for(int i=0;i<500;i++){m.stone(r,{1,2,3},{.5f,.3f,.4f},0x778899);m.rod({0,0,0},{r.f(),r.f(),1},.2f,r.f()*.1f,7,0x123456,2,.3f);m.box({1,1,1},X,Y,Z,3,4);}put(m);done("mesh");}
 {Layout l;for(int j=0;j<640;j+=3)for(int i=0;i<800;i+=3){auto p=l.make(i,j);for(int k=0;k<p.count;k++){put(p.points[k].p.x);put(p.points[k].p.y);put(p.points[k].other);}}done("layout");}
 for(int big=0;big<2;big++){WoodGrid g;g.nx=big?40:12;g.nz=big?40:12;g.ny=90;g.grain=771;g.initialize(.36f,big?.07f:.02f,big?.05f:.022f,8);
  auto all=[&](const WoodGrid& q){std::vector<uint8_t> l(q.layer());for(int j=0;j<q.ny;j++){q.state.layer(j,l.data());for(auto v:l)put(int(v));q.bonds.layer(j,l.data());for(auto v:l)put(int(v));}
   q.changes([](int i,uint8_t v){put(i);put(int(v));});};
  all(g);done("profile");RNG r{4};
  for(int i=0;i<3000;i++){int id=r.pick(g.layer()*g.ny);if(i%3)put(int(g.erase(id)));else put(int(g.sever(id,i%4)));put(g.offset(voronoi::site({float(g.ix(id)),float(g.iy(id)),float(g.iz(id))})));
   put(g.address({r.range(0,g.nx),r.range(0,g.ny),r.range(0,g.nz)}));}
  all(g);done("erase");
  WoodSplit s{45,30,60,{}};for(int c=0;c<g.layer();c++)s.height.push_back(35+r.pick(20));
  for(int c=0;c<g.layer();c++)s.faces(g,c,[](int a,int b,int c,bool d){put(a);put(b);put(c);put(int(d));});done("faces");
  auto top=g,low=g;s.retain(top,true);s.retain(low,false);all(top);all(low);put(top.shaft().first);put(low.shaft().second);done("split");}
}
