#pragma once
#include "Contact.hpp"
#include "Shaping.hpp"

namespace sw {

// Air speed falls off in the boundary layer near the ground. Detached
// leaves and grass sample the same gust in the same part of the world.
inline V3 plantWind(V3 p,float time,float clearance){
    float gust=sinf(p.x*.84f+p.z*.37f+time*1.51f)+.48f*sinf(p.z*1.6f+time*2.39f+p.y);
    return V3{.46f,0,.24f}*(saturate(clearance*3.f)*(.52f+gust));
}

// The same swept contact is available to flexible vegetation and its
// detached litter. A hand, boot or stem has a radius. A sharp tool uses
// the actual paths of its working vertices up to the first hard contact.
struct PlantSweep {
    struct Ray {V3 a,b,velocity;};
    struct Hit {
        V3 point{},push{},velocity{};
        float at=2,pressure=0;
        bool valid()const{return at<=1;}
    };
    std::vector<Ray> path;
    shaping::Extents bounds;
    float radius=0;
    bool sharp=false;
    float energy=0,spent=0;
    int bent=0,torn=0;
    bool near(V3 lo,V3 hi)const{
        return !simd_any(lo>bounds.hi)&&!simd_any(hi<bounds.lo);
    }
    void add(V3 a,V3 b,V3 velocity){
        path.push_back({a,b,velocity});
        bounds.add(simd_min(a,b)-radius);
        bounds.add(simd_max(a,b)+radius);
    }
    template<class Tool>
    void sweep(const Tool& tool,const shaping::Frame& from,const shaping::Frame& to,
               float dt,float stop,bool driven){
        if(!(dt>0&&stop>0))return;
        sharp=driven&&tool.hard&&tool.cutting>.08f;
        radius=sharp?0:.003f;
        for(V3 sample:tool.samples){
            V3 a=from.point(sample),d=to.point(sample)-a;
            V3 velocity=d/dt;
            if(driven&&tool.mode==decltype(tool.mode)::Standard&&simd_dot(velocity,from.x)<=0)continue;
            float speed=simd_length(velocity);
            if(speed<.15f)continue;
            energy=std::max(energy,.5f*tool.kg*sq(speed));
            add(a,a+d*stop,velocity);
        }
    }
    // Closest points of two finite segments. Clamping on just one line
    // would miss an impact on the short side of a tapered leaf.
    static V2 closest(V3 a,V3 b,V3 c,V3 d){
        V3 u=b-a,v=d-c,w=a-c;
        float uu=simd_dot(u,u),vv=simd_dot(v,v),uv=simd_dot(u,v);
        float uw=simd_dot(u,w),vw=simd_dot(v,w);
        float det=uu*vv-uv*uv;
        float t=det>1.e-15f?saturate((uv*vw-vv*uw)/det):0;
        float s=vv>1.e-15f?saturate((vw+t*uv)/vv):0;
        t=uu>1.e-15f?saturate((s*uv-uw)/uu):0;
        return {t,s};
    }
    void triangle(V3 a,V3 b,V3 c,Hit& result)const{
        V3 lo=simd_min(a,simd_min(b,c)),hi=simd_max(a,simd_max(b,c));
        if(!near(lo,hi))return;
        V3 u=b-a,v=c-a,n=cross(u,v);
        if(simd_length_squared(n)<1.e-21f)return;
        ContactIndex::Triangle tri{a,u,v,n,0};
        n=unit(n);
        for(auto& ray:path){
            V3 d=ray.b-ray.a;
            if(simd_any(simd_min(ray.a,ray.b)>hi+radius)||
               simd_any(simd_max(ray.a,ray.b)<lo-radius))continue;
            float t=1.f;
            if(tri.trace(ray.a,d,t)){
                if(!result.valid()||t<result.at||result.pressure<radius){
                    V3 dir=simd_dot(n,ray.velocity)<0?-n:n;
                    result={ray.a+d*t,dir*radius,ray.velocity,t,radius};
                }
                continue;
            }
            if(radius<=0)continue;
            auto offer=[&](float time,V3 q){
                V3 delta=q-(ray.a+time*d);
                float d2=simd_length_squared(delta);
                if(d2>=sq(radius-result.pressure))return;
                float size=sqrtf(d2);
                float contact=radius-size;
                V3 normal=size>.00001f?delta/size:unit(ray.velocity);
                result={q,normal*contact,ray.velocity,time,contact};
            };
            for(float time:{0.f,1.f}){
                V3 p=ray.a+d*time,q=p-n*simd_dot(p-a,n);
                if(simd_dot(cross(u,q-a),n)>=0&&simd_dot(cross(c-b,q-b),n)>=0&&
                   simd_dot(cross(a-c,q-c),n)>=0)offer(time,q);
            }
            V3 tail=c;
            for(auto end:{a,b,c}){
                V2 st=closest(ray.a,ray.b,tail,end);
                offer(st.x,blend(tail,end,st.y));
                tail=end;
            }
        }
    }
};
}
