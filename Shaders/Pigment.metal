// Wet soil deepens in colour. Upward facets catch a cool grazing reflection
// and vertical rock faces darken in narrow, stone-anchored rivulets.
float3 wetPigment(Hit i,uint m,float3 albedo,float d,constant U& u){
    float rain=saturate(u.quality.w);
    if(rain<=0.)return albedo;
    float3 p=i.rest;
    float3 n=i.n;
    float up=saturate(n.y);
    if(m==Earth||m==Stone){
        float patch=noise(floor(p.xz*13.)*.18);
        float edge=1.-saturate(dot(n,(u.eye.xyz-i.p)/max(.01,d)));
        float wet=rain*(.72+.28*patch);
        if(m==Stone){
            float2 q=floor(float2(p.x*.93+p.z,p.y*.16)*12.);
            float line=noise(q*.315);
            wet*=.752+.32*up+.22*smoothstep(.536,.758,line);
        }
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
            albedo=mix(albedo,float3(.591,.67,.342),organic*.77);
            // Large pale strata read through sea mist. A broken dark line
            // and a cool reflected band trace the wet foot of the cliffs.
            if(p.z<-.76&&p.y>-.04){
                float2 bed=floor(float2(p.x+p.z*.72,p.y)*8.)*.125;
                float layer=bed.y*.481+bed.x*.041+cut*.419;
                float band=hash(float2(floor(layer),17.));
                float seam=1.-smoothstep(.022,.087,fract(layer));
                float surge=smoothstep(.35,.93,p.y+cut*.163)*(1.-smoothstep(.83,3.91,p.y+cut));
                float face=1.-smoothstep(.58,.89,abs(n.y));
                float3 chalk=albedo*mix(float3(.796,.839,.914),float3(1.091,1.036,.996),band);
                chalk*=1.-seam*(.092+.12*band);
                chalk+=surge*float3(.008,.124,.083)*(1.-saturate(ndl));
                albedo=mix(albedo,chalk,face*.894*smoothstep(.76,2.08,-p.z));
            }
        }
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
