#pragma once
#include "Math.hpp"
#include <unordered_map>

namespace sw::shaping {

// Triangulate a section in the guide plane before lifting samples onto
// their chosen bonds. Only interior edges can flip. The original skin
// keeps its entire boundary, including thin facets and collinear points.
struct FracturePatch {
    struct Face {int a,b,c;};
    std::vector<V2> points;
    std::vector<Face> faces;
    std::unordered_map<uint64_t,int> owner;
    static uint64_t edge(int i,int j){return (uint64_t(i)<<32)|uint32_t(j);}
    static double cross2(V2 a,V2 b){return double(a.x)*b.y-double(a.y)*b.x;}
    double side(int a,int b,V2 p)const{return cross2(points[b]-points[a],p-points[a]);}
    void set(int i,int a,int b,int c){
        if(i==int(faces.size()))faces.emplace_back();
        faces[i]={a,b,c};
        owner[edge(a,b)]=owner[edge(b,c)]=owner[edge(c,a)]=i;
    }
    // Restore the local Delaunay condition after adding p inside a face.
    void relax(int i,int p,int a,int b){
        auto other=owner.find(edge(b,a));
        if(other==owner.end())return;
        int j=other->second;
        auto t=faces[j];
        int d=t.a==b?t.c:t.b==b?t.a:t.b;
        auto q=points[p],v=points[d];
        double u=side(a,b,q),w=side(b,a,v);
        if(u<=0||w<=0||side(p,a,v)<=0||side(p,d,points[b])<=0)return;
        // Sum of cotangents is negative for an illegal diagonal.
        double test=simd_dot(points[a]-q,points[b]-q)*w+simd_dot(points[a]-v,points[b]-v)*u;
        if(test>=-1.e-8*u*w)return;
        owner.erase(edge(a,b));owner.erase(edge(b,a));
        set(i,p,a,d);set(j,p,d,b);
        relax(i,p,a,d);relax(j,p,d,b);
    }
    bool start(){
        // A closed, star-shaped section admits a fan as the initial
        // triangulation. Open strips and folded contours keep their guide.
        if(points.size()<4||simd_distance_squared(points[1],points.back())>1.e-6f)return false;
        points.pop_back();
        int winding=0;
        for(int j=1;j<int(points.size());j++){
            int k=j+1==int(points.size())?1:j+1;
            double area=cross2(points[j],points[k]);
            if(fabs(area)<1.e-9||area*winding<0)return false;
            winding=area>0?1:-1;
            set(int(faces.size()),0,area>0?j:k,area>0?k:j);
        }
        return true;
    }
    bool insert(V2 q){
        for(int i=0;i<int(faces.size());i++){
            auto [a,b,c]=faces[i];
            if(side(a,b,q)<=1.e-5||side(b,c,q)<=1.e-5||side(c,a,q)<=1.e-5)continue;
            int p=int(points.size()),j=int(faces.size());
            points.push_back(q);
            set(i,p,a,b);set(j,p,b,c);set(j+1,p,c,a);
            relax(i,p,a,b);relax(j,p,b,c);relax(j+1,p,c,a);
            return true;
        }
        return false;
    }
};
}
