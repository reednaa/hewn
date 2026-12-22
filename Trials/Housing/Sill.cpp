#include "World.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;

// Exhaust the available natural sill stock. This geometry check operates
// on references to the specimens at their growth sites. No saved state,
// inventory, or original geometry is changed by the comparison.
int main(){
    int tested=0;
    for(int scene=0;scene<3;scene++){
        World w;
        w.scene=scene;
        w.style=BedStyle::Joined;
        w.build();
        Stock poles,stones;
        for(const auto& resource:w.survival.nodes){
            for(const auto& part:resource.objects){
                if(Housing::fitsLog(HousePart::Deck,*part))poles.push_back(part);
                if(part->item==Item::Stone&&stones.size()<4)stones.push_back(part);
            }
        }
        assert(poles.size()>=2&&stones.size()==4);
        Eye eye{{0,w.ground(0,11.5f)+1.58f,11.5f},0,-.36f};
        auto& h=w.housing;
        h.toggle();
        h.update(w,eye,w.survival.inv);
        auto p=h.proposed();
        assert(h.selected()==HousePart::Deck&&simd_distance(p.center,V2{0,8})<.001f);
        for(size_t k=0;k<poles.size();k++){
            p.stock[0]={poles[k],poles[(k+1)%poles.size()]};
            p.stock[0].insert(p.stock[0].end(),stones.begin(),stones.end());
            Mesh mesh;
            houseArt::deck(mesh,p);
            HouseContact hit;
            hit.add(mesh,0,0,HousePart::Deck,0);
            for(int side:{1,3}){
                for(int j=0;j<=82;j++){
                    V2 q=p.world(0,j*.025f,side);
                    if(hit.blocked(mesh,0,q,p.grade(q))){
                        std::fprintf(stderr,"Obstructed in scene %d at pole %zu side %d\n",scene,k,side);
                        return 1;
                    }
                }
                ++tested;
            }
        }
        std::printf("Scene %d cleared %zu crossings\n",scene,2*poles.size());
    }
    std::printf("All %d crossings cleared\n",tested);
}
