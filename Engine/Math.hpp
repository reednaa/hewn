#pragma once
#include <simd/simd.h>
#include <cmath>
#include <algorithm>
#include <cstdint>
#include <vector>
#include <string>
#include <array>

namespace sw {
using V2 = simd_float2;
using V3 = simd_float3;
using V4 = simd_float4;
using C = uint32_t;

constexpr float pi = 3.14159265359f, tau = 2*pi;
constexpr V3 Y{0,1,0}, X{1,0,0}, Z{0,0,1};
inline float saturate(float x) {return std::clamp(x,0.f,1.f);}
inline float sq(float x){return x*x;}
template<class T> inline T blend(T a,T b,float f){return a+(b-a)*f;}
inline float smooth(float a,float b,float x){
    x=saturate((x-a)/(b-a));
    return x*x*(3-2*x);
}
inline float gauss(float x, float z, float sx,float sz){return expf(-sq(x/sx)-sq(z/sz));}
inline V3 up(V2 xz,float h){return {xz.x,h,xz.y};}
inline V3 unit(V3 v){return v*simd_rsqrt(std::max(1e-17f,simd_length_squared(v)));}
inline V3 cross(V3 a,V3 b){return simd_cross(a,b);}
inline V3 face(V3 a,V3 b,V3 c){return unit(cross(b-a,c-a));}
inline V3 rgb(C c){return V3{float((c>>16)&255),float((c>>8)&255),float(c&255)};}
inline C hex(V3 v){
    v=simd_clamp(v+0.5f,V3{0,0,0},V3{255,255,255});
    return (C(v.x)<<16)|(C(v.y)<<8)|C(v.z);
}
inline C mixColor(C a, C b, float f){return hex(blend(rgb(a),rgb(b),saturate(f)));}
inline C shade(C c,float k){return hex(rgb(c)*k);}
inline uint32_t hash32(uint32_t x){
    x^=x>>16; x*=0x7feb352du; x^=x>>15; x*=0x846ca68bu; x^=x>>16; return x;
}
inline float random2(int x,int z,uint32_t seed=1){
    return float(hash32(uint32_t(x)*0x9e3779b9u + uint32_t(z)*0x52dce729u+seed)>>8)*(1.f/16777216.f);
}
struct RNG {
    uint32_t seed;
    float f(){seed+=0x9e3779b9u; return float(hash32(seed)>>8)*(1.f/16777216.f);}
    void skip(uint32_t draws){seed+=0x9e3779b9u*draws;}
    float range(float a,float b){return blend(a,b,f());}
    int pick(int n){return int(f()*n);}
    bool chance(float p){return f()<p;}
    V2 disk(){float t=f()*tau;return V2{cosf(t),sinf(t)}*sqrtf(f());}
};
inline float noise(float x,float z, uint32_t seed=7){
    int i=floorf(x), j=floorf(z);
    float a=smooth(0,1,x-i),b=smooth(0,1,z-j);
    return blend(blend(random2(i,j,seed),random2(i+1,j,seed),a),
                 blend(random2(i,j+1,seed),random2(i+1,j+1,seed),a),b);
}
inline float fbm(float x,float z){
    return noise(x,z)*0.55f+noise(2.17f*x,2.17f*z,12)*.27f+
           noise(4.4f*x,4.4f*z,18)*.13f+noise(9.3f*x,9.3f*z,22)*.05f;
}
struct Eye {
    V3 p; float yaw=0, pitch=0, fov=64;
    V3 forward() const {return {cosf(pitch)*sinf(yaw),sinf(pitch),-cosf(pitch)*cosf(yaw)};}
    V3 right() const {return {cosf(yaw),0,sinf(yaw)};}
    V3 top() const {return cross(right(), forward());}
    void lookAt(V3 point){
        V3 n=unit(point-p);
        pitch=asinf(std::clamp(n.y,-1.f,1.f));
        yaw=atan2f(n.x,-n.z);
    }
};
}
