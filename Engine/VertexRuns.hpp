#pragma once
#include "Mesh.hpp"
#if __APPLE__
#include <dispatch/dispatch.h>
#endif

namespace sw {
// Destination addresses are fixed in source order before dispatch.
// Each worker writes complete, disjoint runs of rigid vertices.
template<class Size,class Write>
inline void appendRuns(Mesh& mesh,size_t count,Size size,Write write){
    if(!count)return;
    std::vector<size_t> offsets;
    offsets.reserve(count+1);
    offsets.push_back(mesh.v.size());
    for(size_t i=0;i<count;i++)offsets.push_back(offsets.back()+size(i));
    if(offsets.back()==offsets.front())return;
    mesh.v.resize(offsets.back());
    auto* out=mesh.v.data();
    constexpr size_t block=32;
    auto transform=[&](size_t job){
        size_t end=std::min(count,(job+1)*block);
        for(size_t i=job*block;i<end;i++)
            if(offsets[i]!=offsets[i+1])write(i,out+offsets[i]);
    };
    size_t jobs=(count+block-1)/block;
#if __APPLE__
    if(jobs>=3&&offsets.back()-offsets.front()>=16384){
        dispatch_apply_f(jobs,DISPATCH_APPLY_AUTO,&transform,[](void* f,size_t job){
            (*static_cast<decltype(transform)*>(f))(job);
        });
        return;
    }
#endif
    for(size_t job=0;job<jobs;job++)transform(job);
}
}
