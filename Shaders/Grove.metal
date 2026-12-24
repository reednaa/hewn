// Reduced trees, and full ones while they give way to them. See grove.rs.
// Every instance is one run of a shared stream.
struct Piece { uint first; float share; };
// The top byte of a tree's flat word is free. Seven bits of share and one
// that tells which side of the pattern this form takes.
vertex Hit grove(uint vid [[vertex_id]],uint k [[instance_id]],device const Vertex *v [[buffer(0)]],constant U& u [[buffer(1)]],
                 device const float2* support [[buffer(2)]],device const Piece* pieces [[buffer(4)]]){
    Piece p=pieces[k];
    Hit h=placed(vid,v[p.first+vid],u,support);
    if(p.share<1.)h.attrs|=(p.share<0.?1u<<31:0u)|clamp(uint(round(abs(p.share)*127.)),1u,127u)<<24;
    return h;
}
// Small things on the ground, while they fade out between two distances.
// Each triangle takes its share from its first corner.
Hit scatter(uint vid,Vertex a,Vertex first,constant U& u,device const float2* support,float2 range){
    Hit h=placed(vid,a,u,support);
    float share=1.-smoothstep(range.x,range.y,length(first.p-u.eye.xyz));
    if(share<=.004)h.position=float4(0,0,-1,1);
    else if(share<1.)h.attrs|=clamp(uint(round(share*127.)),1u,127u)<<24;
    return h;
}
#define SCATTERED uint vid [[vertex_id]],device const Vertex *v [[buffer(0)]],constant U& u [[buffer(1)]],\
                  device const float2* support [[buffer(2)]],constant float2& range [[buffer(4)]]
// As with solid and pierced, each pass leaves out the triangles of the other.
vertex Hit scattered(SCATTERED){
    if(cutout(v[vid])){Hit h={};h.position=float4(0,0,-1,1);return h;}
    return scatter(vid,v[vid],v[vid-vid%3],u,support,range);
}
vertex Hit scatteredLeaves(SCATTERED){
    if(!cutout(v[vid])){Hit h={};h.position=float4(0,0,-1,1);return h;}
    return scatter(vid,v[vid],v[vid-vid%3],u,support,range);
}
#undef SCATTERED
vertex float4 groveLight(uint vid [[vertex_id]],uint k [[instance_id]],device const Vertex *v [[buffer(0)]],constant U& u [[buffer(1)]],
                         device const Piece* pieces [[buffer(4)]]){
    return float4(lightPos(v[pieces[k].first+vid].p,u),1);
}
// Two forms of one tree divide the samples of every pixel between them. The
// ordered pattern gives neighbouring pixels different shares of their four
// samples, so the resolved edge changes in many small steps.
uint sharing(uint attrs,uint2 at,uint samples){
    uint word=attrs>>24;
    if(!word)return ~0u;
    float share=float(word&127u)/127.;
    uint2 q=at&3u,x=uint2(q.x^q.y,q.y);
    uint rank=(x.x&1u)<<3|(x.y&1u)<<2|(x.x&2u)|(x.y&2u)>>1;
    uint mask=0;
    for(uint s=0;s<samples;s++){
        uint turn=(s*5u+rank)%samples;
        if((float(turn)+(float(rank)+.5)/16.)/float(samples)<share)mask|=1u<<s;
    }
    return word&128u?~mask:mask;
}
// Never end a pixel early here. Its neighbours need it to size their texture.
struct Veiled { float4 color [[color(0)]]; uint mask [[sample_mask]]; };
uint shared(Hit i){return sharing(i.attrs,uint2(i.position.xy),get_num_samples());}
fragment Veiled veiledSurface(Hit i [[stage_in]],LIGHT,texture2d<float> grid [[texture(12)]]){
    return {shadeSurface<Solids,false>(i,u,shadow,local,fine,near,veil,grid),shared(i)};
}
fragment Veiled veiledSurfaceWarm(Hit i [[stage_in]],LIGHT,texture2d<float> grid [[texture(12)]]){
    return {shadeSurface<Solids,true>(i,u,shadow,local,fine,near,veil,grid),shared(i)};
}
fragment Veiled veiledLeaves(Hit i [[stage_in]],LIGHT,texture2d_array<float> leaves [[texture(7)]]){
    return {shadeSurface<Cutouts,false>(i,u,shadow,local,fine,near,veil,{},leaves),shared(i)};
}
fragment Veiled veiledLeavesWarm(Hit i [[stage_in]],LIGHT,texture2d_array<float> leaves [[texture(7)]]){
    return {shadeSurface<Cutouts,true>(i,u,shadow,local,fine,near,veil,{},leaves),shared(i)};
}
