// Rounded heads above flat bases. Coordinates follow the viewing direction so
// camera rotation reveals a continuous sky. Small variations drift in the wind.
float dome(float2 p,float x,float y,float w,float h){
    float2 q=(p-float2(x,y))/float2(w,h);
    return 1.-dot(q,q);
}
float bank(float2 p){
    float v=dome(p,.05,.13,.95,.167);
    v=max(v,dome(p,-.391,.214,.362,.264));
    v=max(v,dome(p,-.174,.336,.268,.317));
    v=max(v,dome(p,.057,.161,.364,.242));
    v=max(v,dome(p,.354,.233,.28,.197));
    v=max(v,dome(p,.53,.171,.192,.156));
    v=max(v,dome(p,-.77,.128,.162,.112));
    v=max(v,dome(p,-.543,.309,.143,.139));
    v=max(v,dome(p,.686,.141,.149,.13));
    v=max(v,dome(p,.196,.349,.128,.124));
    return v;
}
float3 cumulus(float3 background,float2 p,float scale,float seed){
    if(abs(p.x)>1.19||p.y<-.156||p.y>.884)return background;
    float2 q=p+seed;
    float warp=fbm(float2(q.x*6.,q.y*8.));
    float granules=noise(q*30.)*.084;
    float2 cloud=p+(float2(warp,noise(q*8.))-.53)*.103;
    float edge=bank(cloud)+(warp-.5)*.71+granules;
    float base=cloud.y+noise(q*float2(1.,22.))*.088-.067;
    float fill=smoothstep(.012,.048,edge)*smoothstep(-.016,.001,base);
    if(fill<.001)return background;
    float self=bank(cloud+float2(-.077,.114))+.67*(warp-.5)+granules;
    float lit=saturate(1.-self);
    float lower=smoothstep(.12,.46,cloud.y-.16*cloud.x);
    float shine=saturate(lit*.66+lower*.63+warp*.35-.08);
    // Cool flat bases, warm lit shoulders and a narrow pearly rim.
    float3 shade=mix(float3(.526,.707,.936),float3(.721,.799,.933),step(.32,shine));
    shade=mix(shade,float3(.859,.881,.966),step(.534,shine));
    shade=mix(shade,float3(.973,.934,.867),step(.768,shine));
    shade=mix(shade,float3(1.074,1.025,.918),step(.926,shine));
    shade+=float3(.071,.057,.043)*(1.-smoothstep(.018,.09,edge))*smoothstep(.12,.37,p.y);
    return mix(background,shade,fill*scale);
}
float angularDistance(float longitude,float center){
    float turns=(longitude-center)*.159154943;
    return (turns-round(turns))*6.2831853;
}
float3 seaSky(float3 d,float time,float sun){
    float3 horizon=float3(1.,.891,.713);
    float3 c=mix(horizon,float3(.329,.764,.921),smoothstep(-.048,.234,d.y));
    c=mix(c,float3(.096,.427,.782),smoothstep(.062,.61,d.y));
    c=mix(c,float3(.104,.266,.536),smoothstep(.589,1.,d.y));
    if(d.y>.001&&d.y<.79){
        float a=atan2(d.x,-d.z)+sin(time*.017)*.084;
        float2 wind=float2(cos(a),sin(a));
        float2 strip=wind*float2(4.,1.1)+float2(d.y*2.78,d.y*87.);
        float veil=noise(strip+21.92)*.56+noise(wind*7.+float2(d.y*3.,d.y*10.))*.44;
        c+=float3(.083,.088,.068)*smoothstep(.68,.793,veil);
        // Eleven low cloud banks wrap continuously behind the camera.
        float2 repeat=float2(fract(a*1.75070437+.5)-.5,d.y-.062);
        c=cumulus(c,repeat*4.57,.47,3.29);
        c=cumulus(c,float2(angularDistance(a,-.73),d.y-.126)*float2(1.99,1.91),.95,8.);
        c=cumulus(c,float2(angularDistance(a,.688),d.y-.114)*float2(2.38,2.49),.932,2.);
        c=cumulus(c,float2(angularDistance(a,1.86),d.y-.126)*1.754,.93,11.22);
        c=cumulus(c,float2(angularDistance(a,-2.29),d.y-.121)*1.548,.922,14.7);
    }
    return c+float3(1.,.802,.55)*(.147*pow(sun,5.)+.73*pow(sun,127.)+2.*smoothstep(.9991,.9995,sun));
}
float caustic(float2 p,float time){
    float2 cell=floor(p);
    float2 f=fract(p);
    float n=3.,s=3.;
    for(int j=-1;j<=1;j++)for(int i=-1;i<=1;i++){
        float2 a=float2(i,j);
        float2 seed=float2(hash(cell+a),hash(cell+a+float2(27,4)));
        float2 d=a-f+.5+.377*sin(6.283*seed+time*.85);
        float dd=dot(d,d);
        s=min(s,max(n,dd));n=min(n,dd);
    }
    return 1.-smoothstep(.0,.157,s-n);
}
// A low cloud shelf and curtains of rain over the water. All sampling is
// in world directions, including the view reflected from the sea.
float3 showerSky(float3 clearSky,float3 d,constant U& u){
    float rain=saturate(u.quality.w);
    if(rain<=0.)return clearSky;
    float t=u.eye.w;
    float h=max(0.,d.y);
    bool autumn=u.sun.w==1.,dusk=u.sun.w==2.;
    float2 drift=float2(-.022,-.009)*t;
    float2 q=d.xz*(1.14/(.24+h))+drift;
    float cover=fbm(q+float2(1.93,5.45));
    float ripple=noise(q*float2(6.43,4.86)+drift*.91);
    float density=cover*.91+ripple*.09;
    float strata=mix(density,floor(8.*density+.5)*.125,.61);
    float shelf=smoothstep(.08,.37,h+.19*(density-.48));
    float3 horizon=float3(.823,.876,.898);
    float3 ceiling=float3(.279,.433,.578);
    float3 silver=float3(.962,.932,.827);
    if(autumn){
        horizon=float3(.868,.758,.651);
        ceiling=float3(.36,.372,.519);
        silver=float3(1.,.787,.577);
    }else if(dusk){
        horizon=float3(.858,.538,.607);
        ceiling=float3(.202,.164,.402);
        silver=float3(.987,.618,.488);
    }
    float n=autumn?saturate(dot(d,normalize(float3(-.74,.34,-.69)))):saturate(dot(d,u.sun.xyz));
    if(dusk)n=saturate(dot(d,normalize(float3(.234,.293,-1.))));
    float glow=pow(n,dusk?14.:7.);
    float3 storm=mix(horizon,ceiling,smoothstep(.008,.57,h));
    float lip=smoothstep(.392,.618,density)*shelf;
    storm=mix(storm,ceiling*.76,lip*(.342+.42*strata));
    storm+=(.55-strata)*shelf*float3(.46,.422,.377);
    storm=mix(storm,silver,glow*(.67-.38*lip));
    if(h<.34){
        // Broad silver bands break into thinner slanted veils below the
        // shelf. A bright opening remains low on the seaward horizon.
        float2 bearing=d.xz*rsqrt(max(.0001,dot(d.xz,d.xz)));
        float2 lane=bearing+float2(-h*.184-t*.0031,h*.063);
        float front=noise(lane*5.7+float2(3.6,11.42));
        float strands=noise(lane*float2(88.,16.)+float2(0.,h*2.6+t*.079));
        float length=.105+.084*cover+.076*front;
        float curtains=smoothstep(.267,.769,front)*(.62+strands*.42);
        curtains*=(1.-smoothstep(length-.049,length+.083,h))*smoothstep(.0,.049,h);
        storm=mix(storm,mix(horizon,ceiling,.81),curtains*.68);
        storm+=silver*curtains*(.074+.144*strands);
    }
    float opacity=rain*(.755+.215*smoothstep(.167,.69,density));
    if(dusk)opacity*=.92-.648*smoothstep(.957,.999,n);
    return mix(clearSky,storm,opacity);
}
