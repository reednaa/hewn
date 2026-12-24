// Worked surfaces: bare metal, paint and fired clay. See `worked` in
// Engine/mesh.rs. The same light falls on them as on everything else.
float3 sunlight(constant U& u){
    float3 c=u.paint.x==2.?float3(.80,.675,.475):float3(.707,.557,.318);
    return c*(u.sun.w==1.?float3(1.48,1.03,.66):u.sun.w==2.?float3(1.66,.98,1.14):float3(.895,.868,.88));
}
float3 skylight(float up,constant U& u){
    float3 c=u.paint.x==2.?mix(float3(.285,.262,.222),float3(.455,.545,.655),up):mix(float3(.33,.288,.34),float3(.49,.622,.805),up);
    return c*(u.sun.w==1.?float3(1.05,.93,1.01):u.sun.w==2.?float3(.78,.677,1.13):float3(1.073,1.007,1.083));
}
// Sky, far trees and lit ground, blurred as a surface of this roughness
// reflects them.
float3 surround(float3 d,float rough,constant U& u){
    if(u.paint.w<0.)return mix(space(d,u),float3(.045,.05,.065),smoothstep(.05,.4,rough));
    float3 low=float3(1.,.93,.81),high=float3(.44,.60,.76),land=float3(.56,.51,.40),wood=float3(.36,.39,.35);
    if(u.sun.w==1.){low=float3(1.046,.768,.421);high=float3(.46,.60,.74);land=float3(.54,.39,.26);wood=float3(.38,.27,.20);}
    if(u.sun.w==2.){low=float3(1.06,.485,.325);high=float3(.19,.19,.42);land=float3(.29,.22,.29);wood=float3(.19,.15,.23);}
    float wide=.02+rough;
    float3 sky=mix(low,high,smoothstep(-.1-.5*wide,.42+.5*wide,d.y));
    if(rough<.34&&d.y>-.05)sky=mix(atmosphere(d,u),sky,smoothstep(.06,.34,rough));
    // Round a circle, so that the line of trees meets itself.
    float ridge=.05+.17*noise(2.1*d.xz*rsqrt(max(1.e-4,dot(d.xz,d.xz)))+9.);
    sky=mix(wood,sky,mix(smoothstep(ridge-.5*wide,ridge+.5*wide,d.y),.9,smoothstep(.2,1.,rough)*.6));
    return mix(land*(.72+.28*smoothstep(0.,-.6,d.y)),sky,smoothstep(-.55*wide,.55*wide,d.y));
}
// Light mirrored by facets that lean both ways, for light of unit strength.
float facets(float3 n,float3 l,float3 v,float a){
    float3 h=normalize(l+v);
    float nh=saturate(dot(n,h)),nl=saturate(dot(n,l)),nv=max(.02,dot(n,v)),a2=a*a;
    float d=nh*nh*(a2-1.)+1.;
    return a2/(d*d)*.5*nl/(nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2)+1.e-4);
}
// Light that one hot thing sends to a place, and the way it comes from.
float3 lampAt(constant HotSpot& a,float3 p,thread float3& l){
    l=a.at.xyz-p;
    float side=any(a.toward.xyz!=0.)?saturate(-dot(l,a.toward.xyz)/max(a.at.w,1.e-3)):1.;
    return a.color.rgb*(side/(dot(l,l)+a.at.w*a.at.w));
}
// Light of everything hot nearby, for any surface. `v` points at the eye.
float3 lampLight(float3 p,float3 n,float3 v,float3 albedo,float3 mirror,float rough,constant U& u){
    float3 sum=0.;
    for(int k=0;k<int(u.state.y);k++){
        float3 l,light=lampAt(u.lamps[k],p,l);
        float d=length(l)+1.e-5,r=u.lamps[k].at.w;
        l/=d;
        // A big source close by shines past the edge of what faces it.
        float s=r/(d+r);
        float wide=saturate(rough*rough+.5*s);
        sum+=light*(albedo*(saturate((dot(n,l)+s)/(1.+s)))+mirror*min(6.,facets(n,l,v,wide)*rough*rough/max(wide,1.e-3)));
    }
    return sum;
}
// What a body gives off by its own heat. The eye takes less notice of the
// steep rise with temperature, so the exponent is about half the real one.
float3 heatLight(float heat){
    if(heat<=0.)return 0.;
    float t=700.+1500.*heat;
    return float3(1.5,.36,.035)*exp(float3(11000.,12700.,15400.)*(1./1250.-1./t))*smoothstep(0.,.05,heat);
}
float3 worked(Hit i,float3 n,float3 v,float3 albedo,float3 ambient,float3 diffuse,float lit,constant U& u){
    float rough=max(.045,float((i.attrs>>8)&255)/255.),metal=float((i.attrs>>16)&255)/255.,heat=float(i.attrs>>24)/255.;
    float pixel=length(fwidth(i.rest))*.6;
    float smoothness=1.-smoothstep(.35,.6,rough);
    if(u.paint.y==0.&&metal>.5){
        // A cutting tool leaves fine rings across the axis that the surface
        // runs along. A mould leaves grain.
        float3 along=exp(-12.*abs(n));
        along/=along.x+along.y+along.z;
        float3 q=i.rest;
        float marks=0.;
        for(int k=0;k<3;k++){
            if(along[k]<.1)continue;
            marks+=along[k]*((noise(float2(q[k]*2100.,float(k)*7.+.5))-.5)*resolve(1./2100.,pixel)
                             +(noise(float2(q[k]*620.,float(k)*5.+3.5))-.5)*resolve(1./620.,pixel));
        }
        float grain=(noise3(q*520.)-.5)*resolve(1./520.,pixel)+.7*(noise3(q*1300.)-.5)*resolve(1./1300.,pixel);
        float worn=fbm3(q*31.)-.5;
        n=relief(n,i.p,mix(grain*.00016,marks*.000008,smoothness));
        rough=saturate(rough*(1.+.10*worn+.3*marks*smoothness));
        albedo*=1.+mix(.30*grain+.14*worn,.05*marks+.03*worn,smoothness);
        // Scale on hot iron is cooler than the metal below it.
        heat*=1.-.10*smoothstep(-.1,.25,worn+.5*grain);
    }
    // Facets smaller than a pixel widen the highlight instead of sparkling.
    float3 dn=fwidth(n);
    float a=max(rough*rough,.003);
    a=sqrt(saturate(a*a+min(.18,.35*dot(dn,dn))));
    float nv=saturate(-dot(n,v));
    float3 mirror=mix(float3(.04),albedo,metal);
    float3 matte=albedo*(1.-metal);
    float3 color=matte*(ambient+diffuse*lit);
    float ndl=dot(n,u.sun.xyz);
    // Something close by that takes the sun also takes part of the sky.
    float open=1.-.5*(1.-lit)*smoothstep(0.,.3,ndl);
    float4 r=rough*float4(-1.,-.0275,-.572,.022)+float4(1.,.0425,1.04,-.04);
    float g=min(r.x*r.x,exp2(-9.28*nv))*r.x+r.y;
    float3 sheen=mirror*(-1.04*g+r.z)+(1.04*g+r.w);
    color+=sheen*surround(reflect(v,n),rough,u)*open;
    float3 h=normalize(u.sun.xyz-v);
    float3 fresnel=mirror+(1.-mirror)*pow(1.-saturate(dot(h,-v)),5.);
    color+=fresnel*sunlight(u)*(lit*min(9.,facets(n,u.sun.xyz,-v,a)));
    if(u.state.y>0.)color+=lampLight(i.p,n,-v,matte,mirror,rough,u);
    return color+heatLight(heat)*(.75+.25*nv);
}
