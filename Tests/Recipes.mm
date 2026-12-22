#include "RecipeFiles.hpp"
#include <cassert>
using namespace sw;
int main(){@autoreleasepool{
    using namespace work;
    auto b=starters();
    Step include{Op::Include};include.include="field.hatchet@1";
    Design tower{"tower","Tower","Uses a hatchet","Ash","Home","",1,{include}};
    b.entries.emplace(tower.key(),tower);
    auto portable=b.subset({tower.key()});
    assert(portable.entries.size()==2);
    auto forge=portable;
    forge.entries.at(include.include).steps.front().tool.substance=1+int(cells::Kind::Iron);
    assert(files::decode(files::encode(forge)).plan(tower.key())[0].tool.substance==1+int(cells::Kind::Iron));
    auto data=files::encode(portable);
    auto incoming=files::decode(data);
    assert([files::encode(incoming) isEqual:data]);
    assert(files::merged(b,incoming).entries.size()==b.entries.size());
    auto text=[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    assert([text containsString:@"hewnrecipes"]&&[text containsString:@"Hewn"]);
    auto old=[text stringByReplacingOccurrencesOfString:@"hewnrecipes" withString:@"subwrecipes"];
    old=[old stringByReplacingOccurrencesOfString:@"Hewn" withString:@"Subw"];
    auto imported=files::decode([old dataUsingEncoding:NSUTF8StringEncoding]);
    assert([files::encode(imported) isEqual:data]);
    assert(files::merged(b,imported).entries.size()==b.entries.size());
    incoming.entries.at(include.include).name="Heavy axe";
    auto merged=files::merged(b,incoming);
    assert(merged.entries.size()==b.entries.size()+2);
    assert(files::merged(merged,incoming).entries.size()==merged.entries.size());
    assert(merged.entries.at(include.include).name==b.entries.at(include.include).name);
    auto rejects=[](auto f){try{f();return false;}catch(const std::exception&){return true;}};
    auto fullName=portable;
    fullName.entries.at(include.include).name=std::string(160,'X');
    auto conflict=files::merged(b,fullName);
    assert(files::decode(files::encode(conflict)).entries.size()==conflict.entries.size());
    fullName.entries.at(include.include).name+="X";
    assert(rejects([&]{files::encode(fullName);}));
    // Nested guides have their own step numbering. A caller can use the
    // last result of an inclusion, even after a colliding child was forked.
    Step point{Op::Include};point.include="field.stake@1";
    Step plant{Op::Place,{Item::Stick}};plant.target.from=1;
    Design fence{"fence","Fence","Plant a shaped stake","Ash","Home","",1,{{Op::Strike},point,plant}};
    b.entries.emplace(fence.key(),fence);
    auto parts=b.subset({fence.key()});
    parts.entries.at(point.include).steps.back().effort=15;
    auto shared=files::merged(b,files::decode(files::encode(parts)));
    auto variant=std::find_if(shared.entries.begin(),shared.entries.end(),[&](auto& e){return e.second.parent==fence.key();});
    assert(variant!=shared.entries.end());
    auto plan=shared.plan(variant->first);
    assert(plan.size()==14&&plan[2].target.from==1&&plan.back().target.from==12);
    assert(plan[12].effort==15&&shared.plan(fence.key())[12].effort==18);
    parts.entries.at(fence.key()).steps.back().target.from=2;
    assert(rejects([&]{parts.validate();}));
    assert(rejects([]{files::decode([NSMutableData dataWithLength:files::fileLimit+1]);}));
    incoming.entries.erase(include.include);
    assert(rejects([&]{files::merged(b,incoming);}));
    incoming.entries.at(tower.key()).steps[0].include=tower.key();
    assert(rejects([&]{incoming.validate();}));
    assert(rejects([]{files::decode([@"{}" dataUsingEncoding:NSUTF8StringEncoding]);}));
    assert(rejects([&]{files::decode([[text stringByReplacingOccurrencesOfString:@"Bind" withString:@"Run"] dataUsingEncoding:NSUTF8StringEncoding]);}));
    puts("Portable designs, conflict remapping, dependencies and invalid inputs passed.");
}}
