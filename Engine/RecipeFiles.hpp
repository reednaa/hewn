#pragma once
#import <Foundation/Foundation.h>
#include "Blueprint.hpp"
#include <filesystem>

namespace sw::files {
using namespace sw::work;
using Path=std::filesystem::path;
inline NSString* ns(const std::string& s){return [NSString stringWithUTF8String:s.c_str()];}
inline std::string str(id s,size_t limit=160){
    Book::require([s isKindOfClass:NSString.class]&&[s lengthOfBytesUsingEncoding:NSUTF8StringEncoding]<=limit);
    auto p=[s UTF8String];Book::require(p&&strlen(p)==[s lengthOfBytesUsingEncoding:NSUTF8StringEncoding]);
    return p;
}
inline double number(id n){
    Book::require([n isKindOfClass:NSNumber.class]&&CFGetTypeID((__bridge CFTypeRef)n)!=CFBooleanGetTypeID());
    double x=[n doubleValue];Book::require(std::isfinite(x)&&fabs(x)<=1000000);
    return x;
}
inline int integer(id n){double x=number(n);Book::require(x==floor(x));return int(x);}
inline NSArray* array(id a,int max){
    Book::require([a isKindOfClass:NSArray.class]&&[a count]<=NSUInteger(max));return a;
}
inline NSDictionary* dict(id d){Book::require([d isKindOfClass:NSDictionary.class]);return d;}
inline NSArray* vec(V3 p){return @[@(p.x+0.f),@(p.y+0.f),@(p.z+0.f)];}
inline V3 vector(id v){
    NSArray* a=array(v,3);Book::require(a.count==3);
    return {float(number(a[0])),float(number(a[1])),float(number(a[2]))};
}
inline NSDictionary* role(const Role& r){
    return @{@"kind":ns(itemName(r.kind)),@"length":@(r.length),@"diameter":@(r.diameter),
        @"tolerance":@(r.tolerance),@"sharp":@(int(r.sharp)),@"from":@(r.from),@"material":@(r.substance)};
}
inline Role readRole(NSDictionary* d){
    Role r;
    std::string name=str(d[@"kind"]);
    int i=0;
    while(i<itemCount&&name!=itemName(Item(i)))++i;
    Book::require(i<itemCount);
    if(d[@"material"])r.substance=integer(d[@"material"]);
    r.kind=Item(i);r.length=number(d[@"length"]);r.diameter=number(d[@"diameter"]);
    r.tolerance=number(d[@"tolerance"]);r.from=integer(d[@"from"]);
    int flag=integer(d[@"sharp"]);Book::require(flag==0||flag==1);r.sharp=flag;
    return r;
}
inline NSDictionary* document(const Design& d){
    NSMutableArray* rows=[NSMutableArray array];
    for(auto& s:d.steps)
        [rows addObject:@{@"op":ns(verb(s.op)),@"target":role(s.target),@"tool":role(s.tool),
            @"at":vec(s.at),@"angles":vec(s.angles),@"grip":vec(s.grip),@"joules":@(s.effort),
            @"strands":@(s.strands),@"goal":@(s.goal),@"side":@(s.side),@"include":ns(s.include)}];
    return @{@"id":ns(d.id),@"revision":@(d.revision),@"name":ns(d.name),@"description":ns(d.description),
        @"author":ns(d.author),@"collection":ns(d.collection),@"parent":ns(d.parent),@"steps":rows};
}
constexpr size_t fileLimit=8*1024*1024;
inline NSData* encode(const Book& b){
    b.validate();
    NSMutableArray* recipes=[NSMutableArray array];
    for(auto& [k,d]:b.entries)[recipes addObject:document(d)];
    NSData* data=[NSJSONSerialization dataWithJSONObject:@{@"format":@"hewnrecipes",@"version":@2,@"recipes":recipes}
        options:NSJSONWritingSortedKeys error:nil];
    Book::require(data&&data.length<=fileLimit);
    return data;
}
inline Book decode(NSData* data){
    Book::require(data.length>0&&data.length<=fileLimit);
    NSDictionary* root=dict([NSJSONSerialization JSONObjectWithData:data options:0 error:nil]);
    auto format=str(root[@"format"]);
    Book::require((format=="hewnrecipes"||format=="subwrecipes")&&(integer(root[@"version"])==1||integer(root[@"version"])==2));
    Book b;
    for(id record in array(root[@"recipes"],2048)){
        NSDictionary* d=dict(record);
        Design r;
        r.id=str(d[@"id"],80);r.revision=integer(d[@"revision"]);r.name=str(d[@"name"]);
        r.description=str(d[@"description"],2048);r.collection=str(d[@"collection"]);
        r.author=str(d[@"author"]);r.parent=str(d[@"parent"]);
        // The author participates in conflict detection. Keep old field
        // guides identical to their built-in counterparts during import.
        if(format=="subwrecipes"&&r.author=="Subw"&&(r.id.starts_with("field.")||r.id=="examples.latch"))
            r.author="Hewn";
        for(id step in array(d[@"steps"],512)){
            NSDictionary* row=dict(step);
            Step s;
            auto op=str(row[@"op"]);int i=0;
            while(i<int(Op::Count)&&op!=verbs[i])++i;
            Book::require(i<int(Op::Count));s.op=Op(i);
            s.at=vector(row[@"at"]);s.angles=vector(row[@"angles"]);s.grip=vector(row[@"grip"]);
            s.effort=number(row[@"joules"]);s.goal=number(row[@"goal"]);s.side=integer(row[@"side"]);
            if(row[@"strands"])s.strands=integer(row[@"strands"]);
            s.include=str(row[@"include"]);s.target=readRole(dict(row[@"target"]));s.tool=readRole(dict(row[@"tool"]));
            r.steps.push_back(s);
        }
        Book::require(b.entries.emplace(r.key(),r).second);
    }
    b.validate();return b;
}
inline Book read(const Path& path){
    Book::require(std::filesystem::is_regular_file(path)&&std::filesystem::file_size(path)<=fileLimit);
    return decode([NSData dataWithContentsOfFile:ns(path.string())]);
}
inline void write(const Path& path,const Book& b){
    auto data=encode(b);
    if(!path.parent_path().empty())std::filesystem::create_directories(path.parent_path());
    if(![data writeToFile:ns(path.string()) atomically:YES])throw std::runtime_error("Could not write recipe book");
}
// Visit dependencies first. A conflicting child also forks its callers so
// every imported plan retains its meaning. A repeated import is idempotent.
inline Book merged(Book local,const Book& incoming){
    incoming.validate();
    std::map<std::string,std::string> mapped;
    auto add=[&](auto&& self,const std::string& key)->std::string{
        if(mapped.contains(key))return mapped.at(key);
        Design d=incoming.entries.at(key);
        for(auto& s:d.steps)if(s.op==Op::Include)s.include=self(self,s.include);
        if(local.entries.contains(key)&&![document(local.entries.at(key)) isEqual:document(d)]){
            auto name=d.name;
            d.parent=key;
            for(int n=1;;++n){
                d.id="variant-"+std::to_string(n);
                if(incoming.entries.contains(d.key()))continue;
                d.name=name.size()<=150?name+" (variant)":name;
                if(!local.entries.contains(d.key())||[document(local.entries.at(d.key())) isEqual:document(d)])break;
            }
        }
        local.entries.emplace(d.key(),d);
        return mapped[key]=d.key();
    };
    for(auto& [key,r]:incoming.entries)add(add,key);
    local.validate();return local;
}
}
