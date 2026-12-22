// UI is composited in output pixels after the world resolve. Text uses a
// grayscale coverage atlas. The pixel sprites are painted as solid runs.
struct InkPoint { float2 pos,uv; uint tint; uint pad; };
struct InkVarying { float4 position [[position]]; float2 uv; float4 color; };
vertex InkVarying inkVertex(uint id [[vertex_id]],device const InkPoint* vertices [[buffer(0)]]) {
    InkPoint v=vertices[id];
    return {float4(v.pos,0.,1.),v.uv,float4(unpack(v.tint),float(v.tint>>24)/255.)};
}
fragment float4 inkFragment(InkVarying in [[stage_in]],texture2d<float> type [[texture(0)]],
                                 texture2d<float> cards [[texture(1)]]){
    if(in.uv.x<0.) {
        float4 sample=cards.sample(linearClamp,float2(-in.uv.x,in.uv.y));
        return float4(sample.rgb/max(.001,sample.a),sample.a);
    }
    float4 c=in.color;
    c.a*=type.sample(linearClamp,in.uv).r;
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
