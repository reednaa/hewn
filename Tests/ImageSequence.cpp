#include <cstdio>
#include <cstdlib>
#include <vector>
#include <string>
#include <algorithm>
#include <cmath>
// Luma error and change in luma error vs a higher resolution render of
// exactly the same route. Lower is better. The first 12 frames warm history.
int main(int argc,char** argv){
    if(argc<6)return 1;
    int w=atoi(argv[1]),h=atoi(argv[2]),count=w*h;
    puts("path,frames,luma_mae,change_mae,rms_error,edge_mae");
    std::vector<unsigned char>a(count*4),b(count*4);
    std::vector<float> last(count);
    for(int arg=4;arg<argc;arg++){
        FILE *ref=fopen(argv[3],"rb"),*frame=fopen(argv[arg],"rb");
        if(!ref||!frame)return 2;
        double sum=0,delta=0,sq=0,edge=0;
        long total=0,edges=0;
        int n=0;
        while(fread(a.data(),4,count,ref)==size_t(count)){
            if(fread(b.data(),4,count,frame)!=size_t(count))return 3;
            auto luma=[](const unsigned char* p){return p[0]*.0722f+p[1]*.7152f+p[2]*.2126f;};
            for(int i=w;i<count;i++){
                float truth=luma(a.data()+4*i);
                float e=luma(b.data()+4*i)-truth;
                if(n>=12){
                    sum+=fabsf(e);delta+=fabsf(e-last[i]);sq+=e*e;
                    if(fabsf(truth-luma(&a[4*(i-w)]))>32.f){
                        edge+=fabsf(e);
                        edges++;
                    }
                    total++;
                }
                last[i]=e;
            }
            n++;
        }
        if(n<=12)return 4;
        fclose(ref);fclose(frame);
        printf("%s,%d,%.3f,%.3f,%.3f,%.3f\n",argv[arg],n-12,sum/total,delta/total,sqrt(sq/total),edge/edges);
    }
}
