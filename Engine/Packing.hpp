#pragma once
#include "Artifact.hpp"
#include <unordered_map>

namespace sw {
// A slot identifies a location, never a second owner. Negative places are
// the two hands, the sling, the frame and the hauling grip respectively.
struct PackingLayout {
    static constexpr int left=-1,right=-2,sling=-3,worn=-4,tow=-5;
    struct Footprint {
        int w=1,h=1,depth=1;
        std::vector<int> cells;
        bool operator==(const Footprint&)const=default;
    };
    struct Entry {
        uint64_t id;
        int at,turn;
        Footprint shape;
        Item kind;
    };
    int cols=9,rows=6,depth=240;
    std::vector<Entry> entries;
    static Footprint project(const Artifact& a,int turn){
        // Rasterize the projected triangles. Narrow strands bend and bundle.
        if(a.item==Item::Fibre||a.item==Item::Cord){
            int length=std::clamp(int(ceilf(a.length/.6f)),1,2);
            Footprint f{turn%2?length:1,turn%2?1:length,std::max(1,int(ceilf(a.diameter*680)))};
            for(int i=0;i<length;i++)f.cells.push_back(i);
            return f;
        }
        auto pos=[&](const Vertex& v){
            V2 p={v.x,-v.y};
            for(int i=0;i<turn;i++)p={-p.y,p.x};
            return p;
        };
        V2 lo={INFINITY,INFINITY},hi=-lo;
        float z0=INFINITY,z1=-INFINITY;
        for(auto& v:a.shape.v){
            lo=simd_min(lo,pos(v));hi=simd_max(hi,pos(v));z0=std::min(z0,v.z);z1=std::max(z1,v.z);
        }
        V2 ext=hi-lo;
        if(!simd_all(ext>=0)||simd_any(ext>10.f)||!std::isfinite(z1-z0))return {100,100,10000};
        int width=std::max(1,int(ceilf(ext.x/.15f))),height=std::max(1,int(ceilf(ext.y/.15f)));
        Footprint f{width,height,std::max(2,int(ceilf((z1-z0)*1000)))};
        if(width>12||height>12)return f;
        std::array<bool,144> used{};
        auto grid=[&](V2 p){
            V2 q=(p-lo)/simd_max(ext,V2{.00001f,.00001f});
            return q*V2{width-.001f,height-.001f};
        };
        auto mark=[&](V2 p){used[std::clamp(int(p.x),0,width-1)+width*std::clamp(int(p.y),0,height-1)]=true;};
        for(size_t i=0;i+2<a.shape.v.size();i+=3){
            auto p=grid(pos(a.shape.v[i])),b=grid(pos(a.shape.v[i+1])),c=grid(pos(a.shape.v[i+2]));
            int n=1+int(2*std::max({simd_distance(p,b),simd_distance(p,c),simd_distance(b,c)}));
            for(int j=0;j<=n;j++)for(int k=0;k<=n-j;k++)mark(p+(b-p)*(float(j)/n)+(c-p)*(float(k)/n));
        }
        for(int i=0;i<width*height;i++)if(used[i])f.cells.push_back(i);
        return f;
    }
    const Entry* find(uint64_t id)const{
        for(auto& e:entries)if(e.id==id)return &e;
        return nullptr;
    }
    bool covers(const Entry& e,int p)const{
        if(e.at<0||p<0)return e.at==p;
        int dx=p%cols-e.at%cols,dy=p/cols-e.at/cols;
        if(dx<0||dx>=e.shape.w||dy<0||dy>=e.shape.h)return false;
        return std::find(e.shape.cells.begin(),e.shape.cells.end(),dx+dy*e.shape.w)!=e.shape.cells.end();
    }
    uint64_t top(int at)const{
        for(auto i=entries.rbegin();i!=entries.rend();++i)if(covers(*i,at))return i->id;
        return 0;
    }
    int occupied(int at,uint64_t skip=0)const{
        int h=0;
        for(auto& e:entries)if(e.id!=skip&&covers(e,at))h+=e.shape.depth;
        return h;
    }
    bool fits(const Entry& e)const{
        if(e.at==sling&&(e.kind==Item::Log||e.kind==Item::Stick)&&cols==12){
            int count=0;
            for(auto& other:entries)if(other.at==sling&&other.id!=e.id){
                if(other.kind!=Item::Log&&other.kind!=Item::Stick)return false;
                count++;
            }
            return count<5;
        }
        if(e.at<0)return e.at>tow&&(e.at!=worn||e.kind==Item::Pack)&&(!top(e.at)||top(e.at)==e.id);
        auto& f=e.shape;
        if(e.at>=cols*rows||e.at%cols+f.w>cols||e.at/cols+f.h>rows||f.cells.empty())return false;
        for(int cell:f.cells){
            int at=e.at+cell%f.w+(cell/f.w)*cols;
            if(occupied(at,e.id)+f.depth>depth)return false;
            for(auto& other:entries)if(other.id!=e.id&&covers(other,at)){
                if(e.kind!=other.kind||e.at!=other.at||f.w!=other.shape.w||f.h!=other.shape.h||
                   f.cells!=other.shape.cells||e.kind==Item::Assembly)return false;
            }
        }
        return true;
    }
    bool move(ArtifactRef a,int at,int turn){
        if(!a||turn<0||turn>3||at<tow||at==tow||at==worn||a->item==Item::Pack)return false;
        Entry e{a->id,at,turn,project(*a,turn),a->item};
        if(!fits(e))return false;
        std::erase_if(entries,[&](auto& row){return row.id==e.id;});
        entries.push_back(std::move(e));return true;
    }
    bool rotate(ArtifactRef a){
        auto e=find(a->id);
        if(!e||e->at<0)return false;
        int turn=(e->turn+1)%4;
        auto f=project(*a,turn);
        if(f.w>cols||f.h>rows)return false;
        int at=std::min(e->at%cols,cols-f.w)+cols*std::min(e->at/cols,rows-f.h);
        for(int radius=0;radius<cols+rows;radius++)for(int i=0;i<cols*rows;i++)
            if(abs(i%cols-at%cols)+abs(i/cols-at/cols)==radius&&fits({a->id,i,turn,f,a->item}))
                return move(a,i,turn);
        return false;
    }
    int first(const Entry& e)const{
        if(e.at<0||e.shape.cells.empty())return e.at;
        int c=e.shape.cells.front();
        return e.at+c%e.shape.w+(c/e.shape.w)*cols;
    }
    bool place(const Artifact& a,bool basket=false){
        Entry e{a.id,0,0,{},a.item};
        if(a.item==Item::Pack&&!basket){e.at=worn;entries.push_back(e);return true;}
        for(int turn:{0,1}){
            e.turn=turn;e.shape=project(a,turn);
            // Leave separate working pieces accessible where space permits.
            for(int pass=0;pass<2;pass++)for(e.at=0;e.at<cols*rows;e.at++){
                if(pass==0&&a.item!=Item::Fibre&&a.item!=Item::Cord&&a.item!=Item::Arrow&&a.item!=Item::Stick&&top(e.at))continue;
                if(fits(e)){entries.push_back(e);return true;}
            }
        }
        if(!basket&&cols==12&&(e.kind==Item::Log||e.kind==Item::Stick)){
            e.at=sling;
            if(fits(e)){entries.push_back(e);return true;}
        }
        if(!basket)for(int slot:{left,right,sling}){
            e.at=slot;if(!fits(e))continue;entries.push_back(e);return true;
        }
        return false;
    }
    static PackingLayout emptyFor(const Stock& stock,bool basket){
        PackingLayout out;
        if(basket||stockCount(stock,Item::Pack)){
            out.cols=basket?10:12;out.rows=basket?7:9;out.depth=basket?400:340;
        }
        return out;
    }
    // Repack only new or invalidated shapes. Preserve gaps and stack order.
    bool reconcile(const Stock& stock,bool basket=false){
        auto out=emptyFor(stock,basket);
        for(auto& e:entries){
            auto it=std::find_if(stock.begin(),stock.end(),[&](auto& a){return a->id==e.id;});
            if(it==stock.end()||out.find(e.id))continue;
            Entry next{e.id,e.at,e.turn,project(**it,e.turn),(*it)->item};
            if(out.fits(next))out.entries.push_back(std::move(next));
        }
        for(auto& a:stock)if(!out.find(a->id)&&!out.place(*a,basket))return false;
        *this=std::move(out);return true;
    }
};
}
