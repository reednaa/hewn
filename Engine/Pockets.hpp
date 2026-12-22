#pragma once
#include "Packing.hpp"
#include <unordered_set>

namespace sw {
// Slot positions are references, never additional owners. In particular,
// choosing a specimen for a recipe must not shuffle the player's pack.
struct Pockets {
    static constexpr int columns=5, pageSize=columns*4;
    PackingLayout packing;
    std::vector<uint64_t> slots;
    int pages()const{return std::max(1,(int(slots.size())+pageSize-1)/pageSize);}
    uint64_t at(int index)const{return index>=0&&size_t(index)<slots.size()?slots[index]:0;}
    int locate(uint64_t id)const{
        auto i=std::find(slots.begin(),slots.end(),id);
        return id&&i!=slots.end()?int(i-slots.begin()):-1;
    }
    void trim(){while(!slots.empty()&&!slots.back())slots.pop_back();}
    void sync(const Stock& stock,ArtifactRef hauled={}){
        std::unordered_set<uint64_t> remaining;
        for(auto& obj:stock)remaining.insert(obj->id);
        if(hauled)remaining.insert(hauled->id);
        for(auto& id:slots)if(!remaining.erase(id))id=0;
        size_t next=0;
        auto insert=[&](uint64_t id){
            if(!remaining.erase(id))return;
            while(next<slots.size()&&slots[next])++next;
            if(next==slots.size())slots.push_back(0);
            slots[next++]=id;
        };
        for(auto& obj:stock)insert(obj->id);
        if(hauled)insert(hauled->id);
        trim();
    }
    bool move(uint64_t id,int destination){
        int from=locate(id);
        if(from<0||destination<0||destination>=pages()*pageSize)return false;
        if(destination>=int(slots.size()))slots.resize(destination+1);
        std::swap(slots[from],slots[destination]);
        trim();return true;
    }
};
}
