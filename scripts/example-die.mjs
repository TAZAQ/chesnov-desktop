// A 56 mm rounded red die with ivory pips. Bottom-centred, metres.
import fs from 'node:fs';
const pos=[], norm=[], colors=[], idx=[];
const h=.028, edge=.005, half=h-edge, red=[.59,.035,.017], ivory=[.96,.87,.61];
const range=[-1,-.97,-.925,-.875,-.83,-.821,0,.821,.83,.875,.925,.97,1];
for (const [i,count] of [1,6,5,2,3,4].entries()) {
    const sign=i%2?-1:1, k=i>>1;
    function put(x,y,z, n, color) {
        const axis=[0,0,0],normal=[0,0,0];
        for(let j=0;j<3;j++){
            axis[(k+j)%3]=[sign*z,x,sign*y][j];
            normal[(k+j)%3]=[sign*n[2],n[0],sign*n[1]][j];
        }
        axis[1]+=h+.00028;pos.push(...axis);norm.push(...normal);colors.push(...color);
    }
    const l=range.length;
    for(const [a,y] of range.entries())for(const [b,x] of range.entries()){
        const p=[x*h,y*h,h], q=p.map(v=>Math.max(-half,Math.min(half,v)));
        const d=p.map((v,j)=>v-q[j]), n=d.map(v=>v/Math.hypot(...d)), w=q.map((v,j)=>v+n[j]*edge);
        const j=pos.length/3;
        put(...w,n,red);
        if (a&&b)idx.push(j-l-1,j-l,j, j-l-1,j,j-1);
    }
    const dots=[];
    if(count%2)dots.push([0,0]);
    if(count>1)dots.push([1,1],[-1,-1]);
    if(count>3)dots.push([1,-1],[-1,1]);
    if(count===6)dots.push([-1,0],[1,0]);
    for(const [x,y] of dots){
        const j=pos.length/3;
        put(x*.014,y*.014,h+.00027,[0,0,1],ivory);
        for(let m=0;m<24;m++){
            const t=m*Math.PI/12;
            put(x*.014+.00365*Math.cos(t),y*.014+.00365*Math.sin(t),h+.00008,[0,0,1],ivory);
            idx.push(j,j+1+m,j+1+(m+1)%24);
        }
    }
}
const arrays=[pos,norm,colors,idx].map((a,i)=>Buffer.from(new (i===3?Uint32Array:Float32Array)(a).buffer));
const data=Buffer.concat(arrays);
let start=0;
const doc={asset:{version:"2.0"},scene:0,scenes:[{nodes:[0]}],nodes:[{mesh:0}],
    meshes:[{primitives:[{attributes:{POSITION:0,NORMAL:1,COLOR_0:2},indices:3}]}],
    buffers:[{byteLength:data.length}],
    bufferViews:arrays.map(a=>{const byteOffset=start;start+=a.length;return {buffer:0,byteOffset,byteLength:a.length}}),
    accessors:arrays.map((a,i)=>({bufferView:i,componentType:i===3?5125:5126,count:a.length/(i===3?4:12),
        type:i===3?"SCALAR":"VEC3",...(i===0?{min:[-.029,0,-.029],max:[.029,.058,.029]}:{})}))};
const docBytes=Buffer.from(JSON.stringify(doc)), len=(docBytes.length+3)&~3;
const header=Buffer.alloc(20), bin=Buffer.alloc(8);
[0x46546c67,2,len+28+data.length,len,0x4e4f534a].forEach((v,i)=>header.writeUInt32LE(v,4*i));
bin.writeUInt32LE(data.length);bin.writeUInt32LE(0x004e4942,4);
fs.writeFileSync(new URL('../mods/reading/die.glb',import.meta.url),Buffer.concat([header,docBytes,Buffer.alloc(len-docBytes.length,32),bin,data]));
