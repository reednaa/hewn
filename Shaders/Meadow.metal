struct Stem {
    float4 base,shape;
    uint color;
    int cell;
    float bend,phase;
};
struct GrassPose {
    float retained;
    uint joints[3];
};
struct Sprout {
    float3 p,n,c;
};
float3 bladeAxis(uint encoded){
    float2 q=(float2(encoded&65535u,encoded>>16)-32768.f)/32767.f;
    float y=1.f-abs(q.x)-abs(q.y);
    if(y<0.)q=copysign(1.f-abs(q.yx),q);
    return normalize(float3(q.x,y,q.y));
}
Sprout bladePoint(device const Stem& stem,uint point,device const GrassPose& pose,float tick,float2 support){
    // The cutter intersects this same three-segment curve in GrassPose.hpp.
    constexpr uint joint[6]={0,0,1,1,0,1};
    constexpr float edge[6]={-1.,1.,-1.,-1.,1.,1.};
    float start=float(point/6u)/3.;
    float t=min(support.y>1.99?0.:pose.retained,start+float(joint[point%6])/3.);
    float3 p=stem.base.xyz;
    p.y+=support.x;
    float3 n=normalize(float3(stem.shape.x,.147,stem.shape.y));
    if(pose.joints[0]==0){
        float u=saturate(3.*(t-start));
        float end=start+1./3.;
        float arc=mix(start*start,end*end,u);
        float sway=sin(stem.phase+1.42*tick)+.44*sin(.67*stem.phase+2.31*tick);
        float2 lean=stem.shape.xy*(.21*t+.79*arc)+float2(1.,.43)*(arc*stem.bend*sway);
        p.xz+=lean+stem.shape.zw*(1.-t)*edge[point%6];
        p.y+=t*stem.base.w;
    }else{
        float2 side=stem.shape.zw;
        float width=length(side);
        float2 transverse=side;
        for(int i=0;i<3;i++){
            float u=saturate(3.f*t-i);
            float3 axis=bladeAxis(pose.joints[i]);
            float2 lean=stem.shape.xy*(.21f+.79f*(2*i+1)/3.f);
            p+=axis*(u*length(float3(lean,stem.base.w))/3.f);
            float2 next=float2(axis.z,-axis.x);
            if(dot(next,next)>.00001f)side=normalize(next)*(dot(side,next)<0.?-width:width);
            transverse=mix(transverse,side*(1.f-(i+1)/3.f),u);
            if(u>0.){
                float3 normal=cross(axis,float3(side.x,0.,side.y));
                if(dot(normal,normal)>1.e-12f)n=normalize(normal)*(normal.y<0.?-1.:1.);
            }
        }
        p.xz+=transverse*edge[point%6];
    }
    float3 tint=unpack(stem.color)*mix(float3(.549,.608,.685),float3(1.19,1.18,1.057),t);
    return {p,n,tint};
}
vertex Hit meadow(uint id [[vertex_id]],uint blade [[instance_id]],
                   device const Stem* stems [[buffer(0)]], constant U& u [[buffer(1)]],
                   device const float2* data [[buffer(2)]], device const GrassPose* states [[buffer(3)]]){
    device const Stem& stem=stems[blade];
    Sprout s=bladePoint(stem,id,states[blade],u.paint.z,data[stem.cell]);
    Hit h;
    h.p=s.p; h.rest=s.p; h.n=s.n; h.color=s.c; h.attrs=Grass;
    h.position=project(s.p,u);
    h.clip=u.axis.w==1.?s.p.y+.01:1.;
    h.bary=float2(id%3==0,id%3==1);
    return h;
}
vertex float4 meadowLight(uint id [[vertex_id]],uint blade [[instance_id]],
                   device const Stem* stems [[buffer(0)]], constant U& u [[buffer(1)]],
                   device const float2* data [[buffer(2)]], device const GrassPose* states [[buffer(3)]]){
    device const Stem& stem=stems[blade];
    Sprout s=bladePoint(stem,id,states[blade],u.paint.z,data[stem.cell]);
    return float4(lightPos(s.p,u),1.);
}
