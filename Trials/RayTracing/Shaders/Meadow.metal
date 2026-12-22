struct Stem {
    float4 base,shape;
    uint color;
    int cell;
    float bend,phase;
};
struct Sprout {
    float3 p,n,c;
};
Sprout bladePoint(device const Stem& stem, uint point, float cut, float tick, float offset){
    // The cutter intersects this same three-segment curve in Meadow.hpp.
    constexpr uint joint[6]={0,0,1,1,0,1};
    constexpr float sign[6]={-1.,1.,-1.,-1.,1.,1.};
    float start=float(point/6u)/3.;
    float t=min(cut,start+float(joint[point%6])/3.);
    float u=saturate(3.*(t-start));
    float end=start+1./3.;
    float arc=mix(start*start,end*end,u);
    float sway=sin(stem.phase+1.42*tick)+.44*sin(.67*stem.phase+2.31*tick);
    float2 lean=stem.shape.xy*(.21*t+.79*arc)+float2(1.,.43)*(arc*stem.bend*sway);
    float2 transverse=stem.shape.zw*(1.-t)*sign[point%6];
    float3 p=stem.base.xyz;
    p.xz+=lean+transverse;
    p.y+=offset+t*stem.base.w;
    float3 n=normalize(float3(stem.shape.x,.147,stem.shape.y));
    float3 tint=unpack(stem.color)*mix(float3(.549,.608,.685),float3(1.19,1.18,1.057),t);
    return {p,n,tint};
}
vertex Hit meadow(uint id [[vertex_id]],uint blade [[instance_id]],
                   device const Stem* stems [[buffer(0)]], constant U& u [[buffer(1)]],
                   device const float2* data [[buffer(2)]], device const float* retained [[buffer(3)]]){
    device const Stem& stem=stems[blade];
    Sprout s=bladePoint(stem,id,retained[blade],u.paint.z,data[stem.cell].x);
    Hit h;
    h.p=s.p; h.rest=s.p; h.n=s.n; h.color=s.c; h.attrs=Grass;
    h.position=project(s.p,u);
    h.clip=u.axis.w==1.?s.p.y+.01:1.;
    h.bary=float2(id%3==0,id%3==1);
    return h;
}
vertex float4 meadowLight(uint id [[vertex_id]],uint blade [[instance_id]],
                   device const Stem* stems [[buffer(0)]], constant U& u [[buffer(1)]],
                   device const float2* data [[buffer(2)]], device const float* retained [[buffer(3)]]){
    device const Stem& stem=stems[blade];
    Sprout s=bladePoint(stem,id,retained[blade],u.paint.z,data[stem.cell].x);
    return float4(lightPos(s.p,u),1.);
}
