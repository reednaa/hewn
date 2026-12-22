#include "Exhibit.hpp"
#include <set>
#include <cstdio>
#include <cassert>
using namespace sw;

// Repeat the first camera's input trace. Export measurements directly from
// the solved crown and soil, with no changes to the simulation or renderer.
int main(){
    auto w=std::make_unique<World>();
    w->style=BedStyle::Joined;
    w->build();
    Exhibit e;
    auto& b=w->bed;
    auto& f=w->forest;
    auto initial=b.inventory();
    std::set<int> edited;
    int first=-1,last=-1;
    printf("{\"frames\":[");
    constexpr int frames=628;
    for(int i=0;i<frames;i++){
        e.animate(*w,"cutaway",float(i)/(frames-1),1.f/60);
        if(e.releaseTime<0)continue;
        if(first<0) first=i;
        int torn=0;
        for(auto& c:f.debris.chips)torn+=c.foliage;
        long long mineralMg=0;
        for(auto& rock:w->stoneDamage.rocks)mineralMg+=rock.milligrams;
        printf("%s{\"i\":%d,\"soil\":%.6f,\"detached\":%d,\"damage\":%d,\"breaks\":%d,\"peak\":%.3f,\"stone\":%.3f,\"bed\":[",i>first?",":"",i,
               double(f.landing.displaced)/litre,torn,f.landing.stoneAtoms,f.landing.branchBreaks,f.landing.peakStone,mineralMg*.001);
        int n=0;
        Units diff=0;
        for(int id=0;id<int(b.cells.size());++id){
            auto& c=b.cells[id];
            if(c.volume()==c.initial)continue;
            printf("%s[%d,%.4f]",n++?",":"",id,c.offset()*1000.f);
            diff+=c.volume()-c.initial;
            edited.insert(id);
            if(last<0)last=i;
        }
        assert(diff==0);
        printf("],\"wood\":[");
        n=0;
        float bend=0;
        int below=0,close=0;
        std::set<std::pair<float,float>> touching;
        for(auto& d:f.wood){
            if(d.shape.treeId!=f.trees[e.id].shape.treeId)continue;
            Mesh m;d.submit(m);
            for(auto& l:d.shape.limbs){
                if(l.role==TreeRole::Foliage){
                    for(unsigned k=l.first;k<l.first+l.count;k++){
                        if((m.v[k].attrs&255)!=Leaf)continue;
                        V3 p=shaping::xyz(m.v[k]),o=d.pose.point(shaping::xyz(d.shape.v[k]));
                        bend=std::max(bend,simd_distance(o,p));
                        float gap=p.y-woodSupport(*w,p.x,p.z);
                        if(gap<-.001f)below++;
                        if(fabsf(gap)<.005f){
                            ++close;
                            touching.emplace(float(p.x),float(p.z));
                        }
                    }
                }else{
                    int limb=int(&l-d.shape.limbs.data());
                    V3 a=d.point(limb,l.a),q=d.point(limb,l.b);
                    printf("%s[%.4f,%.4f,%.4f,%.4f,%.4f]",n++?",":"",a.x,a.z,q.x,q.z,l.r0+l.r1);
                }
            }
        }
        printf("],\"near\":[");
        n=0;
        for(auto p:touching)printf("%s[%.4f,%.4f]",n++?",":"",p.first,p.second);
        printf("],\"bend\":%.5f,\"below\":%d}",bend,below);
        if(i%20==0||i==frames-1)fprintf(stderr,"frame %d  %d cells, %.4f L, bend %.3fm, near %d, below %d, torn %d\n",i,int(edited.size()),f.landing.displaced/double(litre),bend,close,below,torn);
    }
    assert(!edited.empty()&&initial==b.inventory()&&b.conserved({}));
    printf("],\"cells\":{");
    float lo=1e5f,hi=-1e5f,lz=1e5f,hz=-1e5f;
    for(int id:edited){
        auto& c=b.cells[id];
        printf("%s\"%d\":[",id==*edited.begin()?"":",",id);
        for(int j=0;j<c.count;j++){
            auto p=b.rims[c.start+j].p;
            lo=std::min(lo,p.x);hi=std::max(hi,p.x);lz=std::min(lz,p.y);hz=std::max(hz,p.y);
            printf("%s[%.5f,%.5f]",j?",":"",p.x,p.y);
        }
        printf("]");
    }
    auto impact=f.landing.point;
    printf("},\"impact\":[%.5f,%.5f],\"rock\":[",impact.x,impact.z);
    int triangles=0;
    for(auto& r:w->stoneDamage.rocks){
        for(size_t k=0;k+2<r.original.v.size();k+=3){
            auto v=&r.original.v[k];
            printf("%s[%.4f,%.4f,%.4f,%.4f,%.4f,%.4f]",triangles++?",":"",
                   v[0].x,v[0].z,v[1].x,v[1].z,v[2].x,v[2].z);
        }
    }
    printf("],\"bounds\":[%f,%f,%f,%f],\"first\":%d}\n",lo,hi,lz,hz,last);
    fprintf(stderr,"extent %f %f %f %f, first change %d\n",lo,hi,lz,hz,last);
}
