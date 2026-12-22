// Prints bit patterns for the same operations as examples in src/bin/oracle_math.rs
#include "Math.hpp"
#include "Voronoi.hpp"
#include <cstdio>
#include <cstring>
using namespace sw;
static uint64_t h=1469598103934665603ull;
static void put(float f){uint32_t b;memcpy(&b,&f,4);h=(h^b)*1099511628211ull;}
static void put(V3 v){put(v.x);put(v.y);put(v.z);}
static void put(V2 v){put(v.x);put(v.y);}
int main(){
 RNG r{17};
 const char* n[]={"unit","cross","noise","color","trig","norm","minmax","eye","pow","disk"};
 for(int k=0;k<10;k++){h=1469598103934665603ull;
 for(int i=0;i<200000;i++){
  V3 a{r.range(-9,9),r.range(-9,9),r.range(-9,9)},b{r.range(-3,3),r.range(-30,30),r.range(-.1f,.1f)};
  switch(k){
  case 0:put(unit(a));break; case 1:put(cross(a,b));put(face(a,b,a+b*.3f));break;
  case 2:put(fbm(a.x,b.y));break; case 3:put(float(mixColor(hash32(i),hash32(i+9),a.x)));break;
  case 4:put(sinf(a.x));put(cosf(a.y));put(expf(b.x));put(atan2f(a.x,a.y));put(asinf(b.x/3));put(tanf(a.z));put(acosf(b.x/3));break;
  case 5:put(simd_normalize(a.xz));put(simd_length(a));put(simd_distance(a,b));put(simd_dot(a,b));break;
  case 6:put(simd_min(a,b));put(simd_max(a,b));put(simd_reduce_min(a));put(simd_clamp(a,b-1,b+1));break;
  case 7:{Eye e{a,b.x,b.z};put(e.forward());put(e.top());e.lookAt(b);put(e.yaw);put(e.pitch);break;}
  case 8:put(powf(fabsf(a.x),b.x));put(logf(fabsf(a.x)));put(roundf(a.y));put(fmodf(a.x,b.x));put(hypotf(a.x,b.x));put(cbrtf(a.x));put(tanhf(a.x));break;
  case 9:put(r.disk());break;}
 }
 printf("%s %016llx\n",n[k],h);}
}
