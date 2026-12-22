#pragma once
#include "Mesh.hpp"
#include "Shaping.hpp"

namespace sw {

// Read-only ranges of contiguous faces. A BVH query can be shared by
// a swept edge, an arrow and the many samples on a moving trunk. Face
// addresses still refer to the original placement even after partitioning.
class SurfaceIndex {
    struct Range {
        V3 lo,hi;
        int first,end;
        bool outside(V3 a,V3 b)const{return simd_any(hi<a)||simd_any(lo>b);}
    };
    struct Node : Range {int left=-1,right=-1;};
    std::vector<Range> ranges;
    std::vector<Node> nodes;
    int revision=-1;
    int branch(int first,int end){
        int index=int(nodes.size());
        auto low=ranges[first].lo,high=ranges[first].hi;
        for(int i=first+1;i<end;i++){
            low=simd_min(low,ranges[i].lo);high=simd_max(high,ranges[i].hi);
        }
        nodes.push_back({{low,high,first,end}});
        if(end-first>5){
            auto span=high-low;
            int axis=span.x>span.y?0:1;
            if(span.z>span[axis])axis=2;
            int mid=(first+end)/2;
            std::nth_element(ranges.begin()+first,ranges.begin()+mid,ranges.begin()+end,[=](const Range& a,const Range& b){
                float x=a.lo[axis]+a.hi[axis],y=b.lo[axis]+b.hi[axis];
                return x==y?a.first<b.first:x<y;
            });
            int left=branch(first,mid),right=branch(mid,end);
            nodes[index].left=left;nodes[index].right=right;
        }
        return index;
    }
    template<class F>
    void query(int index,V3 lo,V3 hi,F& visit)const{
        const auto& node=nodes[index];
        if(node.outside(lo,hi))return;
        if(node.left>=0){
            query(node.left,lo,hi,visit);query(node.right,lo,hi,visit);
        }else for(int i=node.first;i<node.end;i++){
            auto& span=ranges[i];
            if(!span.outside(lo,hi))visit(span.first,span.end);
        }
    }
public:
    void fit(const Mesh& mesh,int stamp){
        if(revision==stamp)return;
        ranges.clear();nodes.clear();
        for(int k=0;k<int(mesh.v.size());k+=24){
            int end=std::min(k+24,int(mesh.v.size()));
            shaping::Extents box;
            for(int j=k;j<end;j++)box.add(shaping::xyz(mesh.v[j]));
            ranges.push_back({box.lo,box.hi,k,end});
        }
        if(!ranges.empty())branch(0,int(ranges.size()));
        revision=stamp;
    }
    template<class F>void visit(V3 lo,V3 hi,F&& f)const{
        if(!nodes.empty())query(0,lo,hi,f);
    }
};
}
