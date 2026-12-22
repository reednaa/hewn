#pragma once
#include <cstddef>
#if defined(__APPLE__)
#include <dispatch/dispatch.h>
#endif

namespace sw {
// All workers complete before the caller combines their disjoint ranges.
// Use small fixed partitions to keep scratch space bounded and merge in
// material order, including identical stress scores and triangle windings.
template<class F>
inline void workRanges(int jobs,F run){
#if defined(__APPLE__)
    if(jobs>1){
        dispatch_apply_f(jobs,DISPATCH_APPLY_AUTO,&run,[](void* f,size_t i){
            (*static_cast<F*>(f))(int(i));
        });
        return;
    }
#endif
    for(int job=0;job<jobs;job++)run(job);
}
}
