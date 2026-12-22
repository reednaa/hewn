import { readFileSync, writeFileSync } from 'node:fs'
import assert from 'node:assert/strict'
const csv = readFileSync('Trials/Growth/measure.csv','utf8')
const [header,...rows] = csv.trim().split('\n')
const fields=header.split(',')
const data=rows.map(line=>{
    const values=line.split(',')
    return Object.fromEntries(fields.map((key,i)=>[key,key==='chapter'?values[i]:Number(values[i])]))
})
assert.equal(data.length,798)
for (const [i,r] of data.entries()){
    assert.equal(i,r.frame)
    assert.equal(r.cuts,r.airborne+r.settled)
    assert.ok(Object.values(r).every(v=>typeof v==='string'||Number.isFinite(v)))
}
assert.deepEqual(data.filter(r=>!r.source).map(r=>r.frame),[0,92,218,318,414,586,712])
const html=readFileSync('Trials/Growth/Review.html','utf8').replace('/*FRAME_DATA*/ []',JSON.stringify(data))
new Function(html.split('<script>')[1].split('</script>')[0])
writeFileSync('Output/Field/Growth.csv',csv)
writeFileSync('Output/Field/Growth.html',html)
