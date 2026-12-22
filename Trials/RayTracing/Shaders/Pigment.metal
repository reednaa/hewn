// Pigment is sampled in object or world space. Nothing here changes the
// cap outline, its depth, or which material was exposed by the tool.
float3 pigment(Hit i,uint m,float3 albedo,float d,float ndl,constant U& u){
    float3 p=i.rest;
    float3 n=i.n;
    float2 across=float2(p.x+p.z*.674,p.y+p.x*.159);
    float2 top=p.xz+.192*p.y;
    float2 uv=mix(across,top,smoothstep(.5,.85,abs(n.y)));
    if(m==Earth){
        float2 q=floor(top*112.);
        float flecks=hash(q);
        float grit=.994+.087*(flecks-.5)+.131*step(.944,flecks)-.18*step(flecks,.066);
        albedo*=mix(grit,1.,smoothstep(2.,6.,d));
        if(u.sun.w==0.)albedo=mix(albedo,albedo*float3(.94,.966,1.038),smoothstep(-.08,.43,p.y));
    }else if(m==Stone){
        float2 q=floor(uv*17.);
        float cut=fbm(q*.063);
        float stratum=sin(p.y*7.5+p.x*.75+p.z*1.73+cut*4.);
        float mineral=.923+floor(cut*4.)*.0465+.063*step(.82,stratum)+.047*(hash(q)-.5);
        albedo*=mineral;
        if(u.sun.w==0.){
            float tide=1.-smoothstep(.48,.61,p.y+.19*cut+.09*noise(p.xz*3.));
            albedo*=1.-tide*float3(.264,.268,.23);
            float organic=smoothstep(.62,.675,cut)*smoothstep(.627,.883,n.y)*smoothstep(.52,1.88,p.y);
            albedo=mix(albedo,float3(.591,.67,.342),organic*.83);
        }
    }else if(m==Timber){
        float2 q=float2(p.x*1.18+p.z,p.y*.109);
        float bark=noise(q*9.);
        float crack=noise(floor(q*49.)*.7);
        albedo*=.765+.182*floor(bark*3.)+.108*floor(crack*2.);
        albedo+=float3(.154,.091,.045)*step(.75,bark);
    }else if(m==Leaf){
        float2 q=floor(across*19.5);
        float patch=noise(q*.17)+hash(q)*.274;
        albedo*=.846+floor(patch*4.8)*.073;
        if(u.sun.w==0.){
            float light=step(.721,patch)*saturate(ndl+.55);
            albedo+=float3(.184,.123,.024)*light;
        }
    }else if(m==Plaster){
        float row=floor(p.y*3.4);
        float2 q=floor(float2((p.x+p.z)*2.53+row*.5,row));
        albedo*=.922+.106*hash(q);
    }
    return albedo;
}
