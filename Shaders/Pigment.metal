// Wet soil and stone deepen in colour, soil in patches and stone evenly.
// Upward facets catch a cool grazing reflection.
float3 wetPigment(Hit i,uint m,float3 albedo,float d,constant U& u){
    float rain=saturate(u.quality.w);
    if(rain<=0.)return albedo;
    float3 p=i.rest;
    float3 n=i.n;
    float up=saturate(n.y);
    if(m==Earth||m==Stone){
        float patch=m==Stone?.5:noise(floor(p.xz*13.)*.18);
        float edge=1.-saturate(dot(n,(u.eye.xyz-i.p)/max(.01,d)));
        float wet=rain*(.72+.28*patch);
        if(m==Stone)wet*=.80+.32*up;
        albedo*=1.-wet*float3(.232,.164,.11);
        float shine=edge*edge*wet*up*smoothstep(.34,.68,patch);
        albedo+=float3(.114,.172,.194)*shine;
    }else if(m==Timber){
        albedo*=1.-rain*float3(.074,.062,.036);
    }else if(m==Leaf||m==Grass||m==Petal||m==Fallen){
        albedo*=1.-rain*float3(.113,.056,.019);
        albedo+=float3(.039,.057,.069)*(rain*up*up);
    }
    return albedo;
}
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
    }else if(m==Timber){
        float2 q=float2(p.x*1.18+p.z,p.y*.109);
        float bark=noise(q*9.);
        float crack=noise(floor(q*49.)*.7);
        albedo*=.765+.182*floor(bark*3.)+.108*floor(crack*2.);
        albedo+=float3(.154,.091,.045)*step(.75,bark);
    }else if(m==Leaf||m==Fallen){
        // Use the leaf's material coordinates. Filter the smaller veins
        // away as they approach pixel scale to avoid sparkling in a gust.
        float2 tissue=i.bary;
        float2 footprint=fwidth(tissue);
        float chart=step(0.,tissue.x);
        float across=abs(tissue.y);
        float projection=tissue.x-.23*across;
        float resolution=1.-smoothstep(.025,.095,footprint.x+.18*footprint.y);
        float pattern=fract(7.*projection);
        float branch=1.-smoothstep(.028,.066+footprint.x*4.,min(pattern,1.-pattern));
        float spine=1.-smoothstep(.012,.028+.64*footprint.y,across);
        spine*=1.-smoothstep(.052,.19,footprint.y);
        float veins=saturate(spine+.48*resolution*branch*(1.-smoothstep(.38,.94,across)));
        float sunlit=saturate(.37+ndl*.58);
        float3 veinColor=mix(float3(.082,.09,.028),float3(.37,.34,.065),sunlit);
        albedo+=chart*(veinColor*veins+.033*saturate(tissue.x)*float3(.85,1.,.26));
        float2 q=floor(mix(uv*15.5,tissue*float2(37.,9.),chart));
        float patch=noise(q*.195)+hash(q)*.248;
        float high=step(.798,patch);
        albedo*=.797+floor(patch*4.8)*.084;
        if(u.sun.w==0.){
            float light=high*saturate(ndl+.47);
            albedo+=float3(.168,.146,.039)*light;
            albedo=mix(albedo,albedo*float3(.839,1.027,1.054),.74*(1.-saturate(ndl)));
        }else if(u.sun.w==1.){
            float autumn=step(albedo.g*.91,albedo.r);
            albedo*=mix(float3(.94,1.,.97),float3(1.,.882,.724),autumn*(1.-high));
        }
    }else if(m==Plaster){
        float row=floor(p.y*3.4);
        float2 q=floor(float2((p.x+p.z)*2.53+row*.5,row));
        albedo*=.922+.106*hash(q);
    }
    return wetPigment(i,m,albedo,d,u);
}
