// UI is composited in output pixels after the world resolve. Text uses a
// grayscale mask at the final pixel density. Solid sprites use zero stride.
struct InkPoint { float2 pos,uv; uint tint,start,pitch; };
struct InkVarying { float4 position [[position]]; float2 uv; float4 color; uint2 run [[flat]]; };
vertex InkVarying inkVertex(uint id [[vertex_id]],device const InkPoint* vertices [[buffer(0)]]) {
    InkPoint v=vertices[id];
    return {float4(v.pos,0.,1.),v.uv,float4(unpack(v.tint),float(v.tint>>24)/255.),uint2(v.start,v.pitch)};
}
fragment float4 inkFragment(InkVarying in [[stage_in]],device const uchar* coverage [[buffer(0)]],
                                 texture2d<float> cards [[texture(1)]]){
    if(in.run.x==0xffffffffu) {
        float4 sample=cards.read(uint2(in.uv));
        return float4(sample.rgb/max(.001,sample.a),sample.a);
    }
    float4 c=in.color;
    if(in.run.y>0){
        uint2 at=uint2(in.uv);
        c.a*=float(coverage[in.run.x+at.y*in.run.y+at.x])/255.;
    }
    return c;
}

struct InspectVertex { packed_float3 p; uint color; };
struct InspectVarying { float4 position [[position]]; float3 tint; };
vertex InspectVarying inspectVertex(uint i [[vertex_id]],device const InspectVertex* vertices [[buffer(0)]]) {
    InspectVertex v=vertices[i];
    return {float4(v.p,1.),unpack(v.color)};
}
fragment float4 inspectFragment(InspectVarying in [[stage_in]]){
    return float4(in.tint,1.);
}
