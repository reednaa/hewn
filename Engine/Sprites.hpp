#pragma once
#include "Inventory.hpp"
#include "Math.hpp"

namespace sw {
// Small, original pixel silhouettes. The same glyphs appear in the pack,
// recipe requirements and quick slots, including empty silhouettes.
struct Sprite {
    static constexpr int n=20;
    std::array<C,n*n> data{};
    C pixel(int x,int y)const{return x<0||y<0||x>=n||y>=n?0:data[y*n+x];}
    void block(int x,int y,int w,int h,C c){
        for(int j=y;j<y+h;j++)for(int i=x;i<x+w;i++)
            if(i>=0&&j>=0&&i<n&&j<n)data[j*n+i]=c;
    }
    void line(int x0,int y0,int x1,int y1,int thick,C c){
        int m=std::max(1,std::max(abs(x1-x0),abs(y1-y0)));
        for(int k=0;k<=m;k++)
            block(x0+int(roundf((x1-x0)*k/float(m))),y0+int(roundf((y1-y0)*k/float(m))),thick,thick,c);
    }
    void ring(int x,int y,int rx,int ry,C c,C high){
        int m=22;
        for(int i=0;i<m;i++){
            float a=tau*i/m,b=tau*(i+1)/m;
            line(x+roundf(rx*cosf(a)),y+roundf(ry*sinf(a)),x+roundf(rx*cosf(b)),y+roundf(ry*sinf(b)),1,sinf(a)<-.23f?high:c);
        }
    }
    explicit Sprite(Item type){
        constexpr C brown=0x75412e,red=0xbd6540,oak=0xd88c49,light=0xffcd7e,cream=0xffedb0,
            blue=0x485275,slate=0x829aba,sky=0xc6deeb,white=0xf3fff7,straw=0xeeb452;
        using enum Item;
        switch(type){
            case Stick:
                line(3,15,15,3,3,brown);line(3,15,15,3,2,oak);
                line(2,15,12,5,1,light);line(9,9,8,4,2,brown);line(9,9,8,4,1,oak);
                block(15,3,2,2,cream);block(8,4,1,1,cream);break;
            case Log:
                for(int i=0;i<8;i++){
                    line(1+i,10+i,10+i,2+i,2,i<2?light:i<4?oak:i<6?red:brown);
                }
                line(7,7,10,4,1,brown);line(12,10,15,7,1,brown);
                block(2,10,7,7,oak);block(3,9,5,9,brown);block(1,11,9,5,brown);
                block(3,10,5,7,light);block(2,11,7,5,light);
                ring(5,13,2,2,oak,cream);block(5,13,1,1,brown);break;
            case Stone:
                for(int j=0;j<12;j++){
                    int a=std::max(0,5-j),b=std::max(0,j-7);
                    block(2+a+b,j+4,16-a-b*2,j==11?2:1,blue);
                    if(j<9)block(2+a,j+4,10-a+j/2,1,slate);
                    if(j<6)block(2+a,j+4,8-a,1,sky);
                }
                line(7,4,11,4,1,white);line(4,12,13,8,1,sky);break;
            case Assembly:
                for(int i=0;i<11;i++){
                    block(3+i,15-i-(i/2),13-i,1+i/2,blue);
                    block(3+i,14-i-i/2,10-i/2,1+i/2,slate);
                    block(3+i,13-i-i/2,3,2,sky);
                }
                line(3,14,15,2,1,white);line(8,13,12,8,1,sky);break;
            case Fibre:
                for(int i=0;i<4;i++){
                    int x=2+i*4,y=i%2?4:7;
                    line(x+1,y,10,17,1,i%2?straw:0x8cba61);
                    block(x,y-3,3,5,0x65a7f1);block(x-1,y-2,5,3,0x86cef5);
                    block(x+1,y-2,1,1,cream);block(x,y-3,2,1,sky);
                }
                block(7,13,6,2,light);block(8,15,4,1,brown);break;
            case Cord:
                line(3,11,8,16,2,oak);line(7,16,15,16,1,light);
                block(14,14,3,3,oak);
                for(int j=6;j>=0;j--){
                    ring(8,7+j/2,6-j/4,4,oak,straw);
                    if(j%3==0)ring(8,6+j/2,6-j/4,4,red,cream);
                }
                line(13,5,16,11,2,straw);block(16,11,2,3,light);break;
            case Bow:
                line(2,16,16,2,1,cream);
                line(1,15,4,16,2,brown);line(4,16,11,14,2,oak);
                line(10,14,14,10,2,light);line(14,10,16,4,2,oak);
                line(16,4,16,1,2,brown);line(11,14,14,11,2,red);
                block(4,15,3,1,light);block(16,3,1,4,light);
                line(8,8,14,14,1,oak);block(7,7,3,2,sky);break;
            case Arrow:
                line(3,16,14,5,2,brown);line(3,16,14,5,1,light);
                block(2,13,3,5,red);block(3,15,4,3,oak);line(3,16,6,13,1,cream);
                line(11,4,15,8,1,blue);line(12,4,16,7,2,slate);block(14,3,3,3,sky);
                block(16,2,2,2,white);break;
            case Axe:
            case Pick:
            case Spade:
                line(2,16,13,5,2,brown);line(2,16,13,5,1,light);
                line(2,16,5,13,2,red);
                if(type==Axe){
                    line(8,4,14,10,4,blue);line(7,4,13,10,3,slate);
                    line(10,4,15,9,2,sky);line(6,6,11,11,2,white);
                    line(14,4,11,7,2,brown);line(11,5,14,8,1,straw);
                }else if(type==Pick){
                    line(4,2,10,3,2,slate);line(9,3,15,9,3,blue);
                    line(9,3,15,9,2,sky);line(16,9,17,15,1,slate);
                    block(11,5,3,3,brown);line(11,6,12,7,1,straw);
                }else{
                    line(9,6,13,10,3,blue);line(12,3,16,7,2,slate);
                    line(10,6,13,3,3,sky);line(13,9,16,6,2,slate);
                    block(15,2,3,5,white);block(12,2,5,1,white);
                    line(9,8,11,10,1,straw);
                }
                break;
            case Pack:
                block(6,2,8,15,brown);block(5,4,10,13,red);block(3,8,14,8,oak);
                block(4,4,12,4,straw);block(5,4,10,1,cream);
                block(3,9,14,1,brown);block(4,12,12,1,light);
                for(int i:{6,12}){
                    block(i,4,2,14,brown);block(i,8,2,2,light);block(i,4,1,3,red);
                }
                block(8,11,4,4,red);block(8,11,4,1,straw);break;
            case Count:
                for(int i=0;i<4;i++){
                    block(4+i*3,2+abs(1-i),2,10,brown);
                    block(4+i*3,2+abs(1-i),2,8,light);
                }
                block(4,9,11,6,oak);block(5,9,9,4,light);line(14,12,16,8,2,light);
                block(6,15,7,3,red);break;
        }
        auto original=data;
        for(int j=1;j<n-1;j++)for(int i=1;i<n-1;i++){
            int k=i+n*j;
            if(!original[k]&&(original[k-1]||original[k+1]||original[k+n]||original[k-n]))
                data[k]=0x211b25;
        }
    }
};
}
