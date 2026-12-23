// Naturalistic surfaces, drawn from material coordinates. Every feature fades
// to its mean as it approaches the size of a pixel, so nothing shimmers.
enum Species : uint {Pine,Maple,Fir,Hazel,Birch,Oak,Willow,Juniper};
// The species of a grained surface, as `placed` packs it.
uint speciesOf(uint attrs){return ((attrs>>8)&3)|((attrs>>13)&1)<<2;}
bool broadleaved(uint species){return species!=Pine&&species!=Fir&&species!=Juniper;}
struct Skin { float3 albedo; float height; float gloss; };

float hash3(float3 p){
    p=fract(p*float3(.1031,.103,.0973));
    p+=dot(p,p.yxz+33.33);
    return fract((p.x+p.y)*p.z);
}
float noise3(float3 p){
    float3 i=floor(p),f=fract(p);
    f=f*f*(3.-2.*f);
    return mix(mix(mix(hash3(i),hash3(i+float3(1,0,0)),f.x),mix(hash3(i+float3(0,1,0)),hash3(i+float3(1,1,0)),f.x),f.y),
               mix(mix(hash3(i+float3(0,0,1)),hash3(i+float3(1,0,1)),f.x),mix(hash3(i+float3(0,1,1)),hash3(i+1.),f.x),f.y),f.z);
}
// Weight of a detail with this wavelength. Where it is zero the detail need
// not be worked out, which is most of the screen for the finest ones.
float resolve(float wavelength,float pixel){return 1.-smoothstep(.22,.62,pixel/wavelength);}
float noiseIf(float seen,float3 p){return seen>0.?noise3(p):.5;}
float noiseIf(float seen,float2 p){return seen>0.?noise(p):.5;}
// Cells around a stem. `turns` cells close the circle exactly. Returns the
// distance to the nearest gap between cells, and one random number per cell.
float2 plates(float2 q,float turns,float jitter){
    float2 i=floor(q),f=q-i;
    float a=9.,b=9.,id=0.;
    for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
        float2 c=i+float2(x,y);
        float2 k=float2(c.x-turns*floor(c.x/turns),c.y);
        float2 r=float2(hash(k+3.7),hash(k.yx+51.3));
        float2 d=float2(x,y)+.5+jitter*(r-.5)-f;
        float s=dot(d,d);
        if(s<a){b=a;a=s;id=r.x*.61+r.y*.39;}else b=min(b,s);
    }
    return float2(sqrt(b)-sqrt(a),id);
}
// Bend the normal by a height known only as a function of the pixel.
float3 relief(float3 n,float3 p,float h){
    float3 dx=dfdx(p),dy=dfdy(p);
    float3 a=cross(dy,n),b=cross(n,dx);
    float det=dot(dx,a);
    float3 slope=(dfdx(h)*a+dfdy(h)*b)*sign(det);
    // A steep pixel at a silhouette has no meaningful derivative.
    float limit=1.6*abs(det)/max(1.e-9,length(slope));
    return normalize(abs(det)*n-slope*min(1.,limit));
}
constant float3 barkTone[8]={float3(118,80,60)/255.,float3(100,64,55)/255.,float3(84,57,55)/255.,float3(148,84,46)/255.,
    float3(205,200,188)/255.,float3(102,87,70)/255.,float3(118,106,83)/255.,float3(122,90,69)/255.};
Skin bark(float3 g,uint species,uint girth,float pixel){
    float r=length(g.xz);
    float size=.012*exp2(float(girth));
    float theta=atan2(g.z,g.x)/6.2831853+.5;
    float broad=noise3(g*float3(3.1,1.3,3.1));
    float fine=resolve(.006,pixel);
    float grit=noiseIf(fine,g*float3(210.,130.,210.));
    Skin s;
    s.gloss=0.;
    if(species==Pine){
        // Thick plates between furrows, each built of thin papery scales.
        // Young wood high in the crown only sheds the scales.
        float old=smoothstep(2.6,4.4,float(girth));
        float width=clamp(size*.21,.007,.052);
        float turns=max(5.,round(6.2831853*size/width));
        float3 k=g/width;
        float2 q=float2(theta*turns,g.y/(width*2.7));
        if(resolve(width*.55,pixel)>0.)q+=float2(.75,.42)*(float2(noise3(k*float3(.55,.3,.55)),noise3(k*float3(.55,.3,.55)+7.7))-.5);
        float seen=resolve(width*.55,pixel),ragged=resolve(width*.4,pixel);
        if(ragged>0.)q+=.30*(float2(noise3(k*2.3),noise3(k*2.3+19.))-.5)*ragged;
        float2 c=seen>0.?plates(q,turns,.92):.5;
        float gap=c.x+.10*(noiseIf(seen,k*7.)-.5)*seen;
        float crack=mix(.20,(1.-smoothstep(.0,.17,gap)),seen)*mix(.35,1.,old);
        float shoulder=mix(.5,smoothstep(.05,.42,gap),seen);
        // Scales overlap downward. Each shows a pale lip over a dark edge.
        float sheet=noiseIf(seen,float3(k.x*1.9,k.y*.62+c.y*17.,k.z*1.9))*3.4;
        float lip=fract(sheet),leaf=hash(float2(floor(sheet),c.y*91.));
        float flake=resolve(width*.32,pixel);
        float edge=(1.-smoothstep(.0,.16,lip))*flake;
        float3 plate=mix(float3(.545,.40,.30),float3(.66,.545,.45),mix(.5,c.y*.6+leaf*.4,seen));
        plate=mix(plate,float3(.64,.385,.24),.75*smoothstep(.35,.8,mix(.5,leaf,flake)*.6+broad*.5));
        plate*=mix(.9,.80+.24*shoulder,seen)*(1.-.20*edge)*(1.+.10*(1.-lip)*flake);
        s.albedo=mix(plate,float3(.255,.185,.14),crack*.80);
        s.height=width*(.30*shoulder*old-.10*crack+.05*(1.-lip)*flake);
    }else if(species==Maple){
        // Long shallow ridges that part and rejoin. Young wood is smooth.
        float width=clamp(size*.17,.006,.03);
        float turns=max(6.,round(6.2831853*size/width));
        float2 q=float2(theta*turns+.8*noise(float2(theta*turns*.5,g.y*3.1)),g.y/(width*7.5));
        float old=smoothstep(1.5,4.,float(girth));
        float seen=resolve(width*.6,pixel);
        float2 c=seen>0.?plates(q,turns,.9):.5;
        float crack=mix(.3,1.-smoothstep(.04,.34,c.x),seen)*old;
        float lichen=smoothstep(.63,.71,noise3(g*float3(9.,7.,9.)+31.))*old;
        s.albedo=mix(float3(.47,.435,.39),float3(.60,.57,.515),broad)*(.93+.14*mix(.5,c.y,seen));
        s.albedo=mix(s.albedo,float3(.62,.66,.545),.55*lichen);
        s.albedo=mix(s.albedo,float3(.30,.27,.24),crack*.70);
        s.height=width*-.2*crack;
    }else if(species==Fir){
        // Thin grey bark with resin blisters and short horizontal marks.
        float turns=max(5.,round(6.2831853*size/.021));
        float seen=resolve(.012,pixel);
        float2 c=seen>0.?plates(float2(theta*turns,g.y/.017),turns,.95):.5;
        float blister=smoothstep(.62,1.,c.x)*step(.55,c.y)*seen;
        float thin=resolve(.007,pixel);
        float line=smoothstep(.70,.78,noiseIf(thin,float2(theta*turns*.55,g.y*150.)))*thin;
        float moss=smoothstep(.6,.75,noise3(g*float3(6.,4.,6.)+11.));
        s.albedo=mix(float3(.40,.375,.35),float3(.535,.52,.49),broad);
        s.albedo=mix(s.albedo,float3(.47,.52,.40),.5*moss);
        s.albedo*=1.-.3*line+.13*blister;
        s.height=.0016*blister-.0007*line;
        s.gloss=.25*blister;
    }else if(species==Birch){
        // White paper that peels sideways, short dark pores, and black
        // cracked plates where an old stem has outgrown its paper.
        float old=smoothstep(2.3,4.3,float(girth));
        float turns=max(5.,round(6.2831853*size/.05));
        float2 q=float2(theta*turns,g.y);
        float pore=smoothstep(.70,.80,noise(float2(q.x*1.7,g.y*95.)))*smoothstep(.35,.6,noise(float2(q.x*.8+9.,g.y*13.)));
        pore*=resolve(.010,pixel);
        float curl=smoothstep(.62,.74,noise(float2(q.x*.7+31.,g.y*24.)))*resolve(.03,pixel);
        float2 c=plates(float2(theta*turns+.6*noise(q*float2(2.,9.)),g.y/.11),turns,.95);
        float scar=old*smoothstep(.60,.74,noise3(g*float3(6.,2.6,6.)+5.)+.12*(c.x-.5));
        float young=1.-smoothstep(.4,2.,float(girth));
        s.albedo=mix(float3(.80,.78,.73),float3(.93,.91,.87),broad);
        s.albedo=mix(s.albedo,float3(.86,.69,.55),.55*curl);
        s.albedo=mix(s.albedo,float3(.43,.27,.20),.85*young);
        s.albedo=mix(s.albedo,float3(.20,.18,.17),.80*pore);
        s.albedo=mix(s.albedo,mix(float3(.13,.115,.105),float3(.33,.30,.27),smoothstep(.04,.4,c.x)),scar);
        s.height=.0011*curl-.0008*pore+.012*scar*smoothstep(.02,.35,c.x);
        s.gloss=.10*(1.-scar);
    }else if(species==Oak||species==Willow){
        // Oak splits into short, deep blocks. Willow ridges cross in a net.
        bool oak=species==Oak;
        float width=clamp(size*(oak?.19:.22),.007,oak?.042:.05);
        float turns=max(6.,round(6.2831853*size/width));
        float slant=oak?0.:1.1*(noise3(g*float3(5.,2.2,5.))-.5);
        float2 q=float2(theta*turns+slant+.7*noise(float2(theta*turns*.6,g.y*(oak?7.:4.))),g.y/(width*(oak?3.4:5.5)));
        float old=smoothstep(1.4,3.6,float(girth));
        float seen=resolve(width*.6,pixel);
        float2 c=seen>0.?plates(q,turns,.9):.5;
        float crack=mix(.34,1.-smoothstep(.03,.36,c.x),seen)*old;
        float moss=smoothstep(.57,.72,noise3(g*float3(5.,3.,5.)+17.))*old;
        s.albedo=oak?mix(float3(.42,.375,.32),float3(.555,.51,.45),broad):mix(float3(.47,.43,.35),float3(.60,.56,.46),broad);
        s.albedo*=.92+.17*mix(.5,c.y,seen);
        s.albedo=mix(s.albedo,float3(.40,.45,.27),(oak?.45:.30)*moss);
        s.albedo=mix(s.albedo,float3(.20,.165,.13),crack*.80);
        s.height=width*(oak?-.34:-.26)*crack;
    }else if(species==Juniper){
        // Long red-brown strings that lift away from the stem.
        float turns=max(7.,round(6.2831853*size/.009));
        float2 q=float2(theta*turns+1.4*noise(float2(theta*turns*.3,g.y*6.)),g.y/.12);
        float seen=resolve(.006,pixel);
        float2 c=seen>0.?plates(q,turns,.95):.5;
        float gap=mix(.35,1.-smoothstep(.02,.40,c.x),seen);
        s.albedo=mix(float3(.46,.33,.25),float3(.60,.47,.38),mix(.5,c.y,seen)*.7+broad*.3);
        s.albedo=mix(s.albedo,float3(.24,.15,.11),.7*gap);
        s.height=.0026*(1.-gap)*seen;
    }else{
        float line=smoothstep(.66,.76,noise(float2(theta*19.,g.y*260.)))*resolve(.004,pixel);
        s.albedo=mix(float3(.47,.32,.21),float3(.60,.435,.29),broad)*(1.+.22*line);
        s.height=.0003*line;
        s.gloss=.12;
    }
    s.albedo*=1.+.17*(grit-.5)*fine;
    s.height+=.0007*grit*fine;
    return s;
}
// Growth rings, rays and pores of an exposed face. The same function draws
// end grain, a plain-sawn board and a riven surface.
Skin timber(float3 g,uint species,uint girth,float pixel){
    float r=length(g.xz);
    float size=.012*exp2(float(girth));
    float wander=noise3(float3(g.x*7.,g.y*1.1,g.z*7.));
    float span=species==Pine?.0056:species==Fir?.0047:species==Maple?.0036:species==Birch?.0032:species==Oak?.0029:species==Willow?.0068:species==Juniper?.0013:.0024;
    float phase=(r+.011*(wander-.5)*smoothstep(0.,.03,r))/span;
    float year=floor(phase),t=phase-year;
    float seen=resolve(span,pixel);
    float vigor=.7+.6*hash(float2(year,float(species)));
    float late=smoothstep(.42,.90,t)*(1.-smoothstep(.93,1.,t));
    late=mix(.33,late*vigor,seen);
    float3 early=species==Maple?float3(.925,.82,.665):species==Fir?float3(.93,.845,.68):species==Pine?float3(.945,.80,.545):species==Birch?float3(.93,.85,.72):species==Oak?float3(.83,.67,.47):species==Willow?float3(.93,.82,.70):species==Juniper?float3(.90,.69,.52):float3(.90,.77,.58);
    float3 dark=species==Maple?float3(.79,.625,.45):species==Fir?float3(.765,.58,.38):species==Pine?float3(.775,.49,.245):species==Birch?float3(.83,.70,.53):species==Oak?float3(.60,.43,.27):species==Willow?float3(.79,.62,.48):species==Juniper?float3(.64,.38,.27):float3(.70,.52,.35);
    Skin s;
    s.albedo=mix(early,dark,late*(species==Maple||species==Birch||species==Willow?.5:.78));
    // Heartwood darkens slowly from the pith outward.
    float heart=1.-smoothstep(.34,.50,r/size+.10*(wander-.5));
    s.albedo*=mix(1.,.86,heart*(species==Pine||species==Juniper?1.:species==Oak?1.5:.45))*float3(1.,1.-.035*heart,1.-.10*heart);
    float theta=atan2(g.z,g.x);
    float hair=resolve(.0016,pixel),band=resolve(.003,pixel);
    float fibre=noiseIf(hair,float2(theta*max(r,.012)*1300.+year*7.,g.y*17.));
    s.albedo*=1.+.13*(fibre-.5)*hair;
    float ray=smoothstep(.80,.93,noiseIf(band,float2(theta*46.,year*.3+g.y*28.)));
    s.albedo*=1.+.055*ray*band*(species==Oak?3.2:species==Maple?1.8:1.);
    s.albedo=mix(s.albedo,float3(.36,.21,.12),1.-smoothstep(.0008,.003,r));
    s.height=.00025*late*seen;
    s.gloss=.05;
    return s;
}
// What a lost branch left behind. `q` is the place in the wound's own axes:
// for a side wound y runs up the stem and z around it, for an end x and z are
// the stem's own. See Scar::word for the packing. A height below -1 is outside.
float3 barkMean(uint species){return species==Maple?float3(.46,.425,.38):species==Fir?float3(.45,.43,.40):species==Birch?float3(.80,.78,.73):species==Oak?float3(.44,.40,.34):species==Willow?float3(.50,.46,.38):float3(.50,.35,.26);}
Skin wound(float3 q,uint word,uint species,uint frozen,float pixel,float now){
    float R=.002*exp2(float(word&63)/8.);
    bool end=(word>>6)&1,torn=(word>>7)&1,dead=(word>>22)&1;
    float hours=fmod(now-float((word>>8)&16383)+16384.,16384.)*16./3600.;
    float heal=dead?float(frozen)/7.:saturate((hours-.75)/(2.5+R*130.));
    float dry=smoothstep(.02,.35,hours),grey=smoothstep(.5,5.,hours);
    float seed=float((word>>8)&1023);
    float3 k=float3(q.x,q.y,q.z)/R;
    float a=end?atan2(k.z,k.x):atan2(k.y,k.z);
    float wobble=noise(float2(cos(a),sin(a))*(torn?2.6:1.5)+seed);
    float r=end?length(k.xz):length(float2(k.z,k.y*.86));
    float3 lip=broadleaved(species)&&species!=Hazel?float3(.56,.50,.43):species==Fir?float3(.50,.46,.42):float3(.60,.43,.32);
    float3 bast=broadleaved(species)&&species!=Hazel?float3(.62,.42,.27):float3(.60,.33,.20);
    Skin s={float3(0),-2.,0.};
    // Bare wood: bright at first, then dry, then silver.
    Skin wood=end?timber(float3(q.x,q.y,q.z),species,min(7u,uint(max(0.,round(log2(R/.012))))),pixel)
                 :timber(float3(k.z*R,q.x,k.y*R*.86),species,min(7u,uint(max(0.,round(log2(R/.012))))),pixel);
    float fibre=noise(float2(a*9.+seed,r*(torn?2.:9.)));
    float3 bare=wood.albedo*(torn?.86+.24*fibre:1.);
    bare=mix(bare*float3(1.06,1.03,.98),bare*float3(.90,.80,.66),dry);
    float luma=dot(bare,float3(.3,.59,.11));
    bare=mix(bare,float3(.60,.585,.55)*(.55+.62*luma),.80*grey);
    // Drying wood opens along its rays.
    float spokes=end?7.:5.;
    float ray=abs(fract(a/6.2831853*spokes+.35*noise(float2(floor(a/6.2831853*spokes),seed)))-.5)*6.2831853/spokes*max(r,.05);
    float lengthy=1.35*hash(float2(floor(a/6.2831853*spokes+.5),seed));
    float check=(1.-smoothstep(.010+pixel/R*.4,.030+pixel/R,ray))*step(r,lengthy)*smoothstep(.15,.9,dry*.3+grey)*resolve(.07*R,pixel);
    bare*=1.-.50*check;
    float edge=1.+(torn?.34:.10)*(wobble-.5);
    if(end){
        if(r>1.12)return s;
        s.albedo=bare;s.height=wood.height-.05*R*check;s.gloss=wood.gloss;
        // Bark on a living stub rolls inward from the rim.
        float open=1.-.80*heal*(.85+.3*wobble);
        float roll=smoothstep(open-.02,open+.05,r)*step(.02,heal);
        s.albedo=mix(s.albedo,lip*(.80+.35*fibre),roll);
        s.height+=roll*.10*R*sqrt(saturate((r-open)*6.));
        s.albedo*=1.-.45*step(.02,heal)*(1.-smoothstep(0.,.06,abs(r-open)));
        float ooze=broadleaved(species)&&species!=Hazel?0.:smoothstep(.62,.80,noise(float2(a*6.+seed,2.)))*smoothstep(.70,.86,r)*(1.-smoothstep(.96,1.02,r));
        ooze*=smoothstep(.0,.08,hours+.04)*(dead?.6:1.);
        s.albedo=mix(s.albedo,mix(float3(.90,.58,.20),float3(.82,.74,.58),grey),.7*ooze);
        s.gloss=max(s.gloss,.8*ooze*(1.-.7*grey));
        return s;
    }
    if(q.x<-1.2*R)return s;
    // A tear pulls a tongue of bark down with the branch.
    float tongue=torn?1.75+1.3*wobble:0.;
    float strip=torn&&k.y<0.?abs(k.z)+.10*(fibre-.5)-.80*sqrt(saturate(1.+k.y/max(.1,tongue)))+3.*max(0.,-k.y-tongue):9.;
    float inside=min(r-edge,strip);
    float rim=.16+.10*wobble;
    float open=1.-heal*1.02;
    float shrunk=inside+heal*1.0;
    // The rim frays into the old bark instead of ending on a clean circle.
    float fray=noise(float2(k.y*2.3+seed,k.z*3.1))*.6+noise(float2(k.y*7.+seed,k.z*8.))*.4;
    float lipWidth=(rim+.20*smoothstep(0.,.35,heal))*(.55+.95*fray);
    // Sap: beads at the lower rim, a run below, then a pale crust.
    float runs=0.;
    if(species==Hazel||!broadleaved(species)){
        for(int n=0;n<4;n++){
            float2 h=float2(hash(float2(n,seed)),hash(float2(n+7.,seed)));
            float x=(h.x-.5)*1.5+.16*(noise(float2(k.y*2.1,n+seed))-.5);
            float fall=1.+(species==Maple?.5:2.6)*h.y*h.y*smoothstep(-.02,.5,hours+.05);
            float down=(-k.y-.62*sqrt(max(0.,1.-min(1.,x*x))))/max(.1,fall-.55);
            // Thin where it ran, with a round bead at its lower end.
            float w=(.022+.03*h.y)*(.7+.6*noise(float2(k.y*5.,n)))*smoothstep(0.,.08,down);
            float bead=length(float2((k.z-x)/(.05+.05*h.y),(down-1.)*(fall-.55)/(.10+.08*h.y)));
            float line=down<1.&&down>0.?1.-smoothstep(w*.6,w+.012+pixel/R,abs(k.z-x)):0.;
            runs=max(runs,max(line,1.-smoothstep(.75,1.05+pixel/R*8.,bead)));
        }
        runs*=1.-.75*smoothstep(8.,30.,hours);
    }
    if(shrunk<0.&&open>.03){
        s.albedo=bare;
        s.height=wood.height-.10*R-.05*R*check;
        s.albedo*=1.-.35*(1.-smoothstep(0.,.14,-shrunk));
    }else if(inside<lipWidth){
        // Inner bark while fresh, a smooth rounded roll once it grows.
        float t=saturate((inside-(-heal))/max(.05,lipWidth+heal));
        float grown=smoothstep(.02,.20,heal);
        s.albedo=mix(bast*mix(1.,.62,dry)*(.8+.4*fibre),mix(lip,barkMean(species),.35+.55*t)*(.72+.5*fray)*(.90+.2*noise(float2(k.z*21.,k.y*6.))),grown);
        s.height=R*mix(-.05*(1.-t),.20*sqrt(saturate(t*(1.-t)*4.)),grown);
        // Closed: the two lips meet in one dark upright seam.
        float seam=smoothstep(.93,1.,heal)*(1.-smoothstep(.03,.09+pixel/R,abs(k.z+.10*(noise(float2(k.y*3.,seed))-.5))))*(1.-smoothstep(.55,.8,abs(k.y)));
        s.albedo*=1.-.60*seam;
        s.height-=.07*R*seam;
        // Bark creases hang from an old scar like eyebrows.
        float fold=abs(fract(r*2.6-.2*k.y)-.5);
        s.albedo*=1.-.16*grown*fray*(1.-smoothstep(.06,.22,fold))*smoothstep(.35,.7,r);
    }else if(runs<=0.02)return s;
    if(runs>.02){
        float3 sap=species==Maple?float3(.42,.34,.27):mix(float3(.86,.50,.14),float3(.84,.78,.66),smoothstep(.6,12.,hours));
        if(s.height<-1.){if(runs<.5)return s;s.albedo=sap;s.height=0.;runs=1.;}
        s.albedo=mix(s.albedo,sap,.85*runs);
        s.height+=.05*R*runs;
        s.gloss=max(s.gloss,runs*mix(.9,.15,grey));
    }
    return s;
}
float fbm3(float3 p){return noise3(p)*.54+noise3(p*2.13+5.2)*.28+noise3(p*4.41+9.7)*.18;}
// Same folded seam as mineral::grade, drawn at the size of a pixel.
float oreVein(float3 p,float pixel){
    float seam=p.y+.27*p.x+.19*p.z+.062*sin(4.*p.x-2.*p.z);
    float d=abs(seam-.53*round(seam/.53));
    float ragged=.088*(.55+.75*noise3(p*9.));
    return .62*(1.-smoothstep(ragged-.018-pixel,ragged+pixel,d))*(.6+.4*noise3(p*41.));
}
// Rounded stones of many sizes lying in soil. Returns how far a point is
// inside the nearest one, and a random number for it.
float2 pebbles(float2 q,float amount){
    float2 i=floor(q),best=float2(-1.,0.);
    for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
        float2 c=i+float2(x,y);
        float2 r=float2(hash(c+5.1),hash(c.yx+37.7));
        if(r.x*.5+r.y*.5>amount)continue;
        float2 d=q-c-.25-.5*r;
        float a=r.y*6.28;
        d=float2(d.x*cos(a)+d.y*sin(a),(d.y*cos(a)-d.x*sin(a))*1.45);
        float h=1.-length(d)/(.20+.24*fract(r.x*13.));
        if(h>best.x)best=float2(h,fract(r.y*17.));
    }
    return best;
}
// Undug ground. `cover` is the soil layer plus one, `dry` metres above water.
// The ground needs some twenty layers of noise, so their random numbers are
// drawn once at startup. The pattern repeats after 256 cells of each layer.
kernel void drawGrid(texture2d<float,access::write> grid [[texture(0)]],uint2 at [[thread_position_in_grid]]){
    grid.write(hash(float2(at)),at);
}
// The filter of the hardware has 256 steps between two cells, which is
// enough for a colour but would show as steps in a slope.
float quickNoise(texture2d<float> grid,float2 p){
    constexpr sampler s(coord::normalized,address::repeat,filter::linear);
    float2 i=floor(p),f=p-i;
    return grid.sample(s,fract(i/256.)+(f*f*(3.-2.*f)+.5)/256.,level(0.)).r;
}
float exactNoise(texture2d<float> grid,float2 p){
    constexpr sampler s(coord::normalized,address::repeat,filter::linear);
    float2 i=floor(p),f=p-i;
    f=f*f*(3.-2.*f);
    float4 c=grid.gather(s,fract(i/256.)+1./256.);
    return mix(mix(c.w,c.z,f.x),mix(c.x,c.y,f.x),f.y);
}
float grownNoise(texture2d<float> grid,float2 p){
    return exactNoise(grid,p)*.545+exactNoise(grid,p*2.17+13.5)*.265+exactNoise(grid,p*4.58)*.13+quickNoise(grid,p*9.6)*.06;
}
Skin groundface(float3 p,float3 n,uint cover,float3 color,float pixel,float dry,bool autumn,texture2d<float> grid){
    float2 q=p.xz+.35*p.y;
    float fine=resolve(.006,pixel),small=resolve(.03,pixel),mid=resolve(.25,pixel);
    float broad=grownNoise(grid,q*.55),medium=grownNoise(grid,q*3.7+11.);
    float crumb=small>0.?exactNoise(grid,q*46.):.5,grain=fine>0.?quickNoise(grid,q*310.):.5;
    float luma=dot(color,float3(.3,.59,.11));
    // The colour of a cell says how much grows there.
    float grown=autumn?.35:smoothstep(-.03,.10,color.g-.94*color.r);
    grown*=cover==1u?.6:1.;
    grown=smoothstep(.30,.70,grown+.75*(medium-.5)*mid+.35*(broad-.5));
    float steep=1.-smoothstep(.62,.80,n.y);
    grown*=1.-.85*steep;
    Skin s;
    s.gloss=0.;
    // Bare soil: crumbs, small stones and paler sand near the water.
    // A gravel bed is packed stones, with sand between them by the water and
    // the soil of the place farther up.
    bool bed=cover==4u;
    float sand=cover==1u?1.:max(smoothstep(.62,.82,luma),bed?1.-smoothstep(.45,.85,dry):0.);
    float3 loam=mix(float3(.315,.235,.165),float3(.47,.365,.255),broad)*(.82+.36*medium);
    float3 beach=mix(float3(.66,.565,.43),float3(.80,.72,.585),broad)*(.93+.14*medium);
    float3 soil=mix(loam,beach,sand);
    soil=mix(soil,soil*color/max(.05,luma),.42);
    soil*=1.+(.34-.22*sand)*(crumb-.5)*small+(.15+.10*sand)*(grain-.5)*fine;
    s.height=(.0045-.003*sand)*crumb*small+.0007*grain*fine+.02*(medium-.5)*mid;
    float waves=sand*resolve(.15,pixel);
    if(waves>0.)s.height+=.0022*(sin(q.x*21.+q.y*34.+7.*exactNoise(grid,q*1.9))*.5+.5)*waves;
    // Larger stones are objects of their own. Only the grit of a gravel bed
    // is too small to pick up.
    float seen=bed?resolve(.8/27.,pixel):0.;
    if(seen>0.){
        float size=27.,gravel=smoothstep(.46,.66,grownNoise(grid,q*.9+40.));
        float2 stone=pebbles(q*size+13.,(.42+.30*gravel)*(1.-.75*grown));
        float on=smoothstep(.0,.10+pixel*size,stone.x)*seen;
        float3 tone=mix(float3(.37,.355,.34),float3(.69,.64,.57),stone.y);
        soil=mix(soil*(1.-.35*seen*smoothstep(-.35,.0,stone.x)*(1.-on)),tone*(.86+.25*saturate(stone.x)),on);
        s.height+=on*sqrt(saturate(stone.x))*.30/size;
    }
    // Turf: short tangled blades with old straw and soil between them.
    // Blades cross in fixed directions and the tallest hides the others. A
    // direction that varied from place to place would shear them into swirls,
    // more so the farther a point is from the origin.
    float tuft=small>0.?exactNoise(grid,q*17.):.5;
    float2 bent=q+.010*float2(medium,broad)+.004*float2(tuft,crumb);
    float blade=.5,straw=0.;
    if(resolve(.0115,pixel)>0.&&grown>0.){
    float2 seed=0.;blade=0.;
    for(int k=0;k<4;k++){
        float a=.35+.83*k,c=cos(a),d=sin(a);
        float2 lay=float2(bent.x*c+bent.y*d,bent.y*c-bent.x*d);
        float strand=quickNoise(grid,lay*float2(285.+31.*k,21.+3.*k)+17.*k);
        float rise=strand*(.62+.5*quickNoise(grid,q*float2(23.,29.)+41.*k));
        if(rise>blade){blade=rise;seed=lay*float2(90.,9.)+60.+7.*k;}
    }
    straw=quickNoise(grid,seed);
    blade=saturate(1.45*blade-.32);
    }
    float3 live=autumn?color*float3(.86,.80,.62):mix(color,float3(luma),.30)*float3(.80,.86,.66);
    live*=.70+.42*broad+.26*(tuft-.5)*small;
    live*=1.+.55*(blade-.5)*resolve(.0085,pixel);
    live=mix(live,float3(.60,.52,.32)*(.7+.5*luma),.42*smoothstep(.60,.82,straw)*resolve(.0115,pixel)+.12*smoothstep(.5,.7,medium));
    float edge=smoothstep(.28,.72,grown+.26*(blade-.5)*resolve(.0085,pixel)+.45*(tuft-.5)*small);
    s.albedo=mix(soil,live,edge);
    s.height=mix(s.height,.012*tuft*small+.0016*blade*resolve(.0085,pixel)+.02*(medium-.5)*mid,edge);
    // Wet ground darkens and turns glossy where waves reach it.
    float damp=1.-smoothstep(.02,.34,dry+.16*(medium-.5));
    s.albedo*=mix(float3(1.),float3(.56,.55,.53),damp);
    s.gloss=.35*damp*(1.-edge);
    return s;
}
Skin rockface(float3 p,float3 n,uint type,bool fresh,bool mossy,float3 color,float pixel,float tide){
    float luma=dot(color,float3(.3,.59,.11));
    float broad=fbm3(p*1.35),medium=fbm3(p*6.3+3.1);
    float fine=resolve(.008,pixel),mid=resolve(.09,pixel);
    float grain=noiseIf(fine,p*240.);
    Skin s;
    s.gloss=0.;
    s.height=.018*(medium-.5)*mid+.0011*(grain-.5)*fine;
    float3 tint=mix(float3(luma),color,.42);
    if(type==0){
        // Granite: feldspar, quartz and dark mica, cut by a few pale veins.
        float mica=smoothstep(.67,.76,noiseIf(fine,p*118.+7.)),quartz=smoothstep(.60,.72,noiseIf(fine,p*92.+31.));
        s.albedo=tint*float3(.98,.955,.93)*(.80+.32*broad);
        s.albedo*=1.+fine*(.24*quartz-.40*mica)+.10*(grain-.5)*fine;
        float seam=abs(noise3(p*float3(1.1,2.3,1.1)+17.)-.5);
        float vein=1.-smoothstep(.004+pixel*.6,.014+pixel,seam);
        if(vein>0.)vein*=smoothstep(.5,.62,noise3(p*.8+40.));
        s.albedo=mix(s.albedo,float3(.80,.77,.72),.6*vein);
    }else if(type==1){
        // Sandstone: beds of different grain and iron, worn back unevenly.
        float level=p.y*1.+.10*p.x+.05*p.z+.20*(noise3(p*.7)-.5);
        float bed=level*7.5,layer=floor(bed),f=bed-layer;
        float hard=hash(float2(layer,3.7));
        float lines=resolve(.02,pixel);
        float lamina=noiseIf(lines,float2(level*95.,dot(p.xz,float2(.9,.7))*.8+layer));
        float joint=(1.-smoothstep(.01,.10,min(f,1.-f)))*resolve(.05,pixel);
        if(joint>0.)joint*=smoothstep(.36,.62,noise3(p*float3(2.3,5.,2.3)+layer));
        s.albedo=mix(tint,tint*mix(float3(.86,.80,.73),float3(1.10,1.04,.94),hard),resolve(.13,pixel)*.85+.0);
        s.albedo*=.86+.24*broad+.17*(lamina-.5)*lines;
        s.albedo=mix(s.albedo,s.albedo*float3(1.09,.88,.70),smoothstep(.52,.72,medium)*.45);
        s.albedo*=1.-.13*joint;
        s.albedo*=1.+.16*(grain-.5)*fine;
        s.height+=(.022*hard-.009*joint)*resolve(.10,pixel)*(1.-.7*abs(n.y))+.0035*lamina*lines;
    }else if(type==2){
        // Chalk: soft and pale, with rows of dark flint and rain stains.
        float level=p.y+.06*p.x+.16*(noise3(p*.8)-.5);
        float row=1.-smoothstep(.02,.05,abs(fract(level*.62)-.5));
        float flint=row*resolve(.05,pixel);
        if(flint>0.)flint*=smoothstep(.66,.74,noise3(p*float3(15.,21.,15.)));
        s.albedo=mix(tint,float3(.86,.845,.80),.5)*(.88+.17*broad);
        float stain=smoothstep(.45,.8,noise(float2((p.x+p.z)*3.1,p.y*.35)))*(1.-abs(n.y));
        s.albedo*=1.-.17*stain*float3(.8,.95,1.2);
        s.albedo=mix(s.albedo,float3(.33,.33,.335),.7*flint);
        s.height+=.012*flint*mid;
        s.gloss=.2*flint*mid;
    }else{
        // Slate: thin cleaved sheets with a dull sheen.
        float level=p.y*.86+.44*p.x+.26*p.z+.06*(noise3(p*1.4)-.5);
        float sheet=level*21.,layer=floor(sheet),f=sheet-layer;
        float step=hash(float2(layer,floor(noise3(p*1.7+layer)*3.)));
        float edge=(1.-smoothstep(0.,.17,f))*resolve(.03,pixel);
        s.albedo=mix(tint,float3(.39,.43,.475),.45)*(.80+.22*broad+.17*step*resolve(.05,pixel));
        s.albedo*=1.-.30*edge;
        s.albedo=mix(s.albedo,float3(.52,.39,.28),.35*smoothstep(.62,.78,medium));
        s.height+=.010*step*resolve(.05,pixel)-.004*edge;
        s.gloss=.12;
    }
    // Open cracks follow the joints of every type.
    float crack=0.,joints=resolve(.045,pixel);
    if(joints>0.)for(int k=0;k<2;k++){
        float3 dir=k?float3(.52,.20,-.83):float3(.86,.13,.49);
        float a=dot(p,dir)*(k?.83:.61)+.10*noise3(p*2.3+20.*k)+.025*noise3(p*11.);
        float gap=abs(fract(a)-.5);
        float open=smoothstep(.50,.66,noise3(p*1.15+80.+31.*k+floor(a)*5.));
        crack=max(crack,(1.-smoothstep(.0015+.2*pixel,.0075+.8*pixel,gap))*open);
    }
    crack*=joints;
    s.albedo*=1.-.42*crack;
    s.height-=.008*crack;
    if(fresh){
        s.albedo=mix(s.albedo,s.albedo*1.16+.05,.8);
        s.gloss=max(s.gloss,.08);
        return s;
    }
    // Weathering gathers where water stays. Lichen wants light, moss shade.
    s.albedo*=mix(.80,1.03,smoothstep(-.7,.45,n.y));
    float lichen=smoothstep(.38,.55,broad)*smoothstep(-.15,.3,n.y);
    if(lichen>0.){
        float ragged=resolve(.03,pixel);
        lichen*=smoothstep(.665,.70,noise3(p*13.+90.)+.35*(noiseIf(ragged,p*47.)-.5)*ragged);
        float3 crust=mix(float3(.70,.715,.63),float3(.735,.60,.26),step(.63,noise3(p*2.2+33.)));
        s.albedo=mix(s.albedo,crust,.72*lichen*mix(.55,1.,mid));
        s.height+=.0016*lichen*fine;
    }
    float moss=smoothstep(.54,.82,n.y+.42*(medium-.5)+.30*(broad-.5));
    if(mossy&&moss>0.){
        float cushion=noise3(p*55.)*.6+noise3(p*140.)*.4;
        moss=smoothstep(.25,.6,moss+.35*(cushion-.5)*resolve(.02,pixel));
        s.albedo=mix(s.albedo,mix(float3(.20,.27,.105),float3(.43,.50,.185),cushion*.7+.3*broad),moss);
        s.height+=.013*moss*(.6+.4*cushion)*mid;
    }
    // The foot of a sea rock is dark with weed and never dries.
    float wet=1.-smoothstep(.18,.52,p.y-tide+.25*(medium-.5));
    s.albedo=mix(s.albedo,s.albedo*float3(.42,.45,.40),wet);
    s.gloss=max(s.gloss,.5*wet);
    return s;
}
// Coverage of the leaves carried by one plate, in its tissue coordinates:
// `x` along the rib, `y` across it. Also returns shade, and lift from the plate.
struct Blade { float cover,tone,rib,lift; };
Blade needles(float2 q,float2 w,uint species,float seed){
    float side=q.y<0.?1.:0.;
    float s=abs(q.y);
    Blade b={0.,.5,0.,0.};
    // Fir needles stand in flat rows. Pine needles sweep forward in tufts.
    float count=species==Fir?31.:23.;
    float sweep=species==Fir?.12:.36;
    // Each step away joins neighbouring needles into fewer, wider ones, so
    // a distant shoot keeps its comb-like edge instead of filling in.
    float grain=count*(w.x+sweep*w.y);
    float level=clamp(ceil(log2(max(grain,1.e-4)/.62)),0.,2.);
    count=floor(count*exp2(-level)+.5);
    grain=count*(w.x+sweep*w.y);
    for(int layer=0;layer<2;layer++){
        float bend=sweep*(layer?.72:1.)*s*(1.+(species==Fir?-.2:.35)*s);
        float t=(q.x-bend)*count+.5*layer+7.*seed+.37*side;
        float id=floor(t),f=t-id-.5;
        float2 r=float2(hash(float2(id,side+2.*layer+13.*seed)),hash(float2(id+71.,side+2.*layer)));
        float tip=(species==Fir?.86:.80)+.36*(r.x-.3);
        // Needles near the tip of the shoot are shorter and close it.
        tip*=smoothstep(-.10,.10,id/count+.09)*(1.-.45*smoothstep(.55,1.,(id-7.*seed)/count));
        float width=(species==Fir?.29:.215)*(1.-.75*smoothstep(.55,1.,s/tip));
        width=max(width,.36*min(1.,grain));
        float d=abs(f+.32*(r.y-.5)*(1.-s)*.5)-width;
        float cover=(1.-smoothstep(-.5*grain,.5*grain+.02,d))*(1.-smoothstep(tip-w.y,tip+w.y,s));
        if(cover>b.cover){b.cover=cover;b.tone=.32+.5*r.y+.16*(1-layer);b.lift=f/max(.05,width);}
    }
    float stem=1.-smoothstep(.020,.032+w.y,s);
    stem*=1.-smoothstep(.90,.97,q.x);
    b.rib=stem;
    b.cover=max(b.cover,stem);
    // Beyond the size of a needle the shoot becomes one ragged silhouette.
    float far=smoothstep(.9,2.2,grain);
    float ragged=step(s,.34+.62*noise(float2(q.x*7.+seed*31.,side*5.)));
    b.cover=mix(b.cover,ragged,far);
    b.tone=mix(b.tone,.52,far);
    return b;
}
// One five-pointed leaf with its stalk at the origin, growing toward +x.
float lobed(float2 p,float size,float pixel,thread float& vein){
    p/=size;
    p.y=abs(p.y);
    float best=.24-length(p-float2(.16,0.));
    vein=0.;
    for(int k=0;k<3;k++){
        float2 dir=k==0?float2(1.,0.):k==1?float2(.60,.80):float2(-.30,.954);
        float reach=k==0?1.:k==1?.86:.50;
        float t=dot(p,dir)/reach,v=abs(p.x*dir.y-p.y*dir.x);
        if(t<0.)continue;
        // Broad at the base with one pair of shoulders below a sharp tip.
        float half_=reach*(.27*(1.-t)+.105*(1.-smoothstep(.50,.62,t))*smoothstep(.12,.55,t));
        best=max(best,min(half_-v,(1.-t)*reach));
        vein=max(vein,(1.-smoothstep(.010,.026+pixel/size,v))*(1.-smoothstep(.7,.95,t)));
    }
    return best*size;
}
// A single leaf with its stalk at the origin: oval for birch and hazel, long
// for willow, and with rounded bays for oak.
float oval(float2 p,float size,float pixel,uint species,thread float& vein){
    p/=size;
    p.y=abs(p.y);
    float t=saturate(p.x);
    float wide=species==Willow?.115:species==Oak?.30:species==Birch?.34:.43;
    float belly=species==Oak?1.5:species==Birch?.72:species==Willow?.85:.95;
    float edge=wide*sin(3.14159265*pow(t,belly));
    if(species==Oak)edge*=1.+.30*cos(t*25.)*smoothstep(.08,.3,t);
    float h=min(edge-p.y,min(p.x,1.-p.x)+.02);
    vein=(1.-smoothstep(.010,.03+pixel/size,p.y))*(1.-smoothstep(.75,1.,t));
    if(species!=Willow){
        float rib=abs(fract((p.x-.55*p.y)*6.5)-.5)/6.5;
        vein=max(vein,.6*(1.-smoothstep(.006,.022+pixel/size,rib)));
    }
    return h*size;
}
Blade lobes(float2 q,float2 w,uint species,float seed){
    Blade b={0.,.5,0.,0.};
    // Small leaves lie in loose rows and overlap like tiles.
    float2 dense=species==Willow?float2(5.2,3.1):species==Birch?float2(6.,2.6):float2(4.4,1.75);
    float rows=species==Willow||species==Birch?3.:2.;
    float2 p=q*dense;
    float pixel=max(w.x*dense.x,w.y*dense.y);
    float best=-9.;
    float2 cell=floor(p/float2(.74,.88));
    for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
        float2 c=cell+float2(x,y);
        if(c.y<-rows||c.y>rows-1.)continue;
        float2 r=float2(hash(c+seed*97.),hash(c.yx+19.+seed*53.));
        float2 at=(c+float2(.18+.45*r.x,.28+.44*r.y))*float2(.74,.88);
        if(at.x<-.15||at.x>.92*dense.x)continue;
        float a=(at.y>0.?1.:-1.)*(.35+.55*abs(at.y)*.6)+.9*(r.x-.5);
        float2 d=p-at;
        d=float2(d.x*cos(a)+d.y*sin(a),d.y*cos(a)-d.x*sin(a));
        float vein;
        float h=species==Maple?lobed(d+float2(.22,0.),.62+.22*r.y,pixel,vein)
                              :oval(d+float2(species==Willow?.62:.36,0.),(species==Willow?1.35:.80)+.26*r.y,pixel,species,vein);
        float order=h>0.?1.+fract(r.x*7.+r.y*3.):h;
        if(order>best){
            best=order;b.tone=.16+.68*fract(r.y*5.3);b.lift=d.y*1.5;
            b.cover=smoothstep(-pixel,pixel*.6,h);
            b.tone+=.17*vein*resolve(.16,pixel);
        }
    }
    float stem=1.-smoothstep(.010,.018+w.y,abs(q.y));
    if(stem*step(q.x,.93)>b.cover){b.cover=stem;b.rib=1.;}
    // Farther away single leaves merge into a frayed spray, never a tile.
    float far=smoothstep(.55,1.5,pixel);
    float frayed=step(abs(q.y)+.55*abs(q.x-.5),.62+.55*noise(float2(q.x*7.+seed*31.,q.y*6.)));
    b.cover=mix(b.cover,frayed,far);
    b.tone=mix(b.tone,.5,.7*far);
    return b;
}
// The shapes above are drawn once at startup, for every size a leaf can have
// on the screen. Four shoots of each species, mirrored for four more.
constant float LeafSpan=1.36;
kernel void drawLeaves(texture2d_array<float,access::write> sheet [[texture(0)]],constant uint& level [[buffer(0)]],
                       uint3 at [[thread_position_in_grid]]){
    float2 size=float2(max(1u,sheet.get_width()>>level),max(1u,sheet.get_height()>>level));
    float2 q=(float2(at.xy)+.5)/size,w=1./size;
    q.y=(q.y*2.-1.)*LeafSpan;w.y*=2.*LeafSpan;
    uint species=at.z/4u;
    float seed=float(at.z&3u)/4.+.03;
    Blade b=broadleaved(species)?lobes(q,w,species,seed):needles(q,w,species,seed);
    sheet.write(float4(b.cover,b.tone,b.rib,clamp(b.lift,-1.,1.)*.5+.5),at.xy,at.z,level);
}
Blade foliage(float2 tissue,uint kind,texture2d_array<float> sheet){
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,mip_filter::linear,max_anisotropy(4));
    uint species=(kind&7)-1,seed=(kind>>3)&15;
    float turn=seed&4?-1.:1.;
    float4 c=sheet.sample(s,float2(tissue.x,.5+.5*turn*tissue.y/LeafSpan),species*4u+(seed&3u));
    return {c.r,c.g,c.b,turn*(c.a*2.-1.)};
}
