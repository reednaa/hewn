#pragma once
#import <CoreText/CoreText.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <algorithm>
#include <cmath>
#include <cstring>
#include <map>
#include <tuple>
#include <string>
#include <stdexcept>

namespace sw {

// Shape and rasterize each line once at its final device size. A cached run
// is grayscale coverage, independent of its colour and screen position.
// Appending fresh bytes is safe while previous commands read the prefix.
// On a reset we allocate a new buffer and let Metal retain the old one.
struct LabelCache {
    struct Run {
        uint32_t start,pitch,height;
        float left,up,advance;
        bool shortened;
    };
    using Key=std::tuple<std::string,int,float,float,float>;
    std::map<Key,Run> lines;
    id<MTLDevice> device=nil;
    id<MTLBuffer> bytes=nil;
    size_t used=0;
    float scale=0;

    void begin(float pixelScale){
        if(scale!=pixelScale||used>16*1024*1024||lines.size()>2048){
            scale=pixelScale;
            used=0;
            lines.clear();
            bytes=nil;
        }
    }
    void reserve(size_t count){
        if(bytes&&used+count<=bytes.length)return;
        size_t capacity=1024*1024;
        while(capacity<used+count)capacity*=2;
        auto next=[device newBufferWithLength:capacity options:MTLResourceStorageModeShared];
        if(!next)throw std::runtime_error("Could not allocate interface text");
        if(used)memcpy(next.contents,bytes.contents,used);
        next.label=@"Interface lettering";
        bytes=next;
    }

    static CTLineRef shape(NSString* text,int face,float pixels,float tracking){
        const CFStringRef names[]={CFSTR("AvenirNext-DemiBold"),CFSTR("Georgia-Bold"),CFSTR("Menlo-Bold")};
        id font=CFBridgingRelease(CTFontCreateWithName(names[face],pixels,nullptr));
        NSMutableDictionary* attrs=[@{(__bridge NSString*)kCTFontAttributeName:font,
                      (__bridge NSString*)kCTForegroundColorFromContextAttributeName:@YES} mutableCopy];
        if(tracking!=0)attrs[(__bridge NSString*)kCTKernAttributeName]=@(tracking);
        auto string=[[NSAttributedString alloc] initWithString:text attributes:attrs];
        return CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)string);
    }
    const Run& get(const std::string& s,int face,float size,float track,float limit){
        Key key{s,face,size,track,limit};
        auto found=lines.find(key);
        if(found!=lines.end())return found->second;
        if(limit>0){
            // Reuse text measured for a panel or prompt that fits unchanged.
            auto measured=lines.find({s,face,size,track,0.f});
            if(measured!=lines.end()&&measured->second.advance<=limit*scale)return measured->second;
        }
        NSString* text=[[NSString alloc] initWithBytes:s.data() length:s.size() encoding:NSUTF8StringEncoding];
        if(!text)text=@"�";
        float px=size*scale,spacing=track*scale;
        float bound=(limit>0?limit:1200.f)*scale;
        auto line=shape(text,face,px,spacing);
        float length=CTLineGetTypographicBounds(line,nullptr,nullptr,nullptr);
        // A long user name or recipe must not shrink to a hairline. Keep
        // the type readable and use a real, glyph-aware ellipsis if needed.
        if(length>bound){
            px*=std::max(.93f,bound/length);
            CFRelease(line);
            line=shape(text,face,px,spacing);
        }
        bool shortened=CTLineGetTypographicBounds(line,nullptr,nullptr,nullptr)>bound+.01;
        if(shortened){
            auto token=shape(@"…",face,px,spacing);
            auto fitted=CTLineCreateTruncatedLine(line,bound,kCTLineTruncationEnd,token);
            CFRelease(line);
            line=fitted?fitted:CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)[[NSAttributedString alloc] initWithString:@""]);
            CFRelease(token);
        }
        CGFloat ascent=0,descent=0;
        length=CTLineGetTypographicBounds(line,&ascent,&descent,nullptr);
        float pad=ceilf(.14f*px)+1;
        float up=ceilf(ascent)+pad;
        uint32_t rows=uint32_t(up+ceilf(descent)+pad);
        uint32_t pitch=(uint32_t(ceilf(length)+pad*2)+15)&~15u;
        size_t count=size_t(rows)*pitch;
        reserve(count);
        auto* address=static_cast<unsigned char*>(bytes.contents)+used;
        memset(address,0,count);
        auto space=CGColorSpaceCreateDeviceGray();
        auto ctx=CGBitmapContextCreate(address,pitch,rows,8,pitch,space,kCGImageAlphaNone);
        CGColorSpaceRelease(space);
        if(!ctx){CFRelease(line);throw std::runtime_error("Could not draw interface text");}
        CGContextSetShouldSmoothFonts(ctx,false);
        CGContextSetShouldAntialias(ctx,true);
        CGContextSetShouldSubpixelPositionFonts(ctx,true);
        CGContextSetGrayFillColor(ctx,1,1);
        CGContextSetTextPosition(ctx,pad,rows-up);
        CTLineDraw(line,ctx);
        CGContextRelease(ctx);
        CFRelease(line);
        Run run{uint32_t(used),pitch,rows,pad,up,length,shortened};
        used+=count;
        return lines.emplace(std::move(key),run).first->second;
    }
};
}
