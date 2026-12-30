// One-time import and reproducible export from the original procedural kit.
// node scripts/export-world.mjs <generated> <destination> [model name]
// Layout is a seed. Never overwrite an artist's existing arrangement.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';

export function exportWorld(source, out, only) {
    const models = new Set(), layout = [], textures = new Map();
    function read(name) {
        const file = fs.readFileSync(path.join(source, name + '.glb'));
        const length = file.readUInt32LE(12);
        const g = JSON.parse(file.subarray(20, 20 + length));
        return {g, data: file.subarray(length + 28)};
    }
    function write(name, bytes) {
        const file = path.join(out, name);
        fs.mkdirSync(path.dirname(file), {recursive: true});
        if (!fs.existsSync(file) || !bytes.equals(fs.readFileSync(file)))
            fs.writeFileSync(file, bytes);
    }
    const room = read('studio'), g = room.g;
    // The old exporter batched disconnected objects by material. Partition
    // triangles exactly once, re-index all attributes, retain UVs and normals.
    function separate(i, test) {
        const mesh = g.meshes[g.nodes[i].mesh];
        const left = [], right = [];
        for (const prim of mesh.primitives) {
            function values(id) {
                const a = g.accessors[id], v = g.bufferViews[a.bufferView];
                if (v.byteStride || a.sparse) throw Error('Expected packed attributes');
                const T = {5126:Float32Array,5125:Uint32Array,5123:Uint16Array,5121:Uint8Array}[a.componentType];
                const width = {SCALAR:1,VEC2:2,VEC3:3,VEC4:4}[a.type];
                return new T(room.data.buffer, room.data.byteOffset + (v.byteOffset || 0) + (a.byteOffset || 0), a.count * width);
            }
            const pos = values(prim.attributes.POSITION);
            const faces = values(prim.indices);
            const sides = [[], []];
            for (let j = 0; j < faces.length; j += 3) {
                const tri = faces.subarray(j, j + 3);
                const belongs = Array.from(tri, k => test(pos[3*k], pos[3*k+1], pos[3*k+2]));
                if (belongs.some(Boolean) && !belongs.every(Boolean)) throw Error('Split crosses triangle in ' + mesh.name);
                sides[+belongs[0]].push(...tri);
            }
            function store(id, array, count, bounds) {
                const view = g.bufferViews.push({buffer:0, byteLength:array.byteLength, bytes:Buffer.from(array.buffer)}) - 1;
                return g.accessors.push({componentType:g.accessors[id].componentType, type:g.accessors[id].type,
                    bufferView:view, count, ...bounds}) - 1;
            }
            for (let side = 0; side < 2; side++) {
                const indices = sides[side];
                if (!indices.length) continue;
                const keys = [...new Set(indices)];
                const map = new Map(keys.map((k, j) => [k, j]));
                const attributes = {};
                for (const [k, id] of Object.entries(prim.attributes)) {
                    const old = values(id), n = old.length / g.accessors[id].count;
                    const arr = new old.constructor(keys.length * n);
                    keys.forEach((v, j) => arr.set(old.subarray(v*n, v*n+n), j*n));
                    const bounds = {};
                    if (k === 'POSITION') {
                        const axis = a => keys.map(v => pos[3*v+a]);
                        bounds.min = [0,1,2].map(a=>Math.min(...axis(a)));
                        bounds.max = [0,1,2].map(a=>Math.max(...axis(a)));
                    }
                    attributes[k] = store(id, arr, keys.length, bounds);
                }
                (side ? right : left).push({...prim, attributes,
                    indices:store(prim.indices, faces.constructor.from(indices, k=>map.get(k)), indices.length)});
            }
        }
        mesh.primitives = left;
        const copy = g.meshes.push({...mesh, primitives:right}) - 1;
        return g.nodes.push({...g.nodes[i], mesh:copy}) - 1;
    }

    // Write only reachable buffers, preserving repeated mesh instances within a module.
    function model(name, input, roots, origin=[0,0,0], yaw=0) {
        if (models.has(name)) throw Error('Duplicate model ' + name);
        models.add(name);
        if (only && only !== name) return;
        const {g, data} = input;
        const m = {asset:g.asset, extensionsUsed:g.extensionsUsed, scene:0, scenes:[{nodes:[]}],
            nodes:[], meshes:[], materials:[], textures:[], images:[], samplers:[], accessors:[], bufferViews:[]};
        const chunks = [];
        let size = 0;
        function map(key, copy) {
            const ids = new Map();
            return i => {
                if (i === undefined || ids.has(i)) return ids.get(i);
                const dest = m[key].push(null) - 1;
                ids.set(i, dest);
                m[key][dest] = copy(g[key][i]);
                return dest;
            };
        }
        const view = map('bufferViews', v=>{
            const {bytes, ...rest} = v;
            const start = v.byteOffset || 0;
            const pad = (4 - v.byteLength%4)%4;
            chunks.push(bytes || data.subarray(start, start + v.byteLength), Buffer.alloc(pad));
            const offset = size;
            size += v.byteLength + pad;
            return {...rest, byteOffset:offset};
        });
        const acc = map('accessors', a=>({...a, bufferView:view(a.bufferView)}));
        const image = map('images', a=>{
            // A single shared image asset for wood, normals and packed PBR maps.
            if (!a.name?.endsWith('.jpg')) return {...a, bufferView:view(a.bufferView)};
            if (!/^[\w.-]+$/.test(a.name)) throw Error('Invalid image name');
            const v = g.bufferViews[a.bufferView], start=v.byteOffset||0;
            const bytes = data.subarray(start,start+v.byteLength);
            if (textures.has(a.name) && !textures.get(a.name).equals(bytes))
                throw Error('Conflicting textures: ' + a.name);
            textures.set(a.name, bytes);
            write('textures/'+a.name, bytes);
            return {name:a.name,uri:'../textures/'+a.name};
        });
        const sampler = map('samplers', a=>a);
        const texture = map('textures', a=>({...a, sampler:sampler(a.sampler), source:image(a.source)}));
        const material = map('materials', a=>JSON.parse(JSON.stringify(a, (k,v)=>
            k.endsWith('Texture') && v.index !== undefined ? {...v,index:texture(v.index)} : v)));
        const mesh = map('meshes', a=>({...a, primitives:a.primitives.map(p=>({...p,indices:acc(p.indices),
            attributes:Object.fromEntries(Object.entries(p.attributes).map(([k,v])=>[k,acc(v)])),
            material:material(p.material)}))}));
        const node = map('nodes', a=>({...a, mesh:mesh(a.mesh), children:a.children?.map(node)}));
        const ids = roots.map(node);
        if (origin.some(Boolean) || yaw) {
            const [x,y,z] = origin, s = Math.sin(yaw), c = Math.cos(yaw);
            m.scenes[0].nodes = [m.nodes.push({name:'Local frame', children:ids,
                translation:[-x*c+z*s,-y,-x*s-z*c], rotation:[0,-Math.sin(yaw/2),0,Math.cos(yaw/2)]}) - 1];
        } else m.scenes[0].nodes = ids;
        for (const k of Object.keys(m)) if (Array.isArray(m[k]) && !m[k].length) delete m[k];
        m.buffers = [{byteLength:size}];
        const json = Buffer.from(JSON.stringify(m)), len = (json.length + 3) & ~3;
        const header = Buffer.alloc(20), bin = Buffer.alloc(8);
        [0x46546c67,2,28+len+size,len,0x4e4f534a].forEach((v,i)=>header.writeUInt32LE(v,4*i));
        bin.writeUInt32LE(size); bin.writeUInt32LE(0x004e4942,4);
        write(name + '.glb', Buffer.concat([header,json,Buffer.alloc(len-json.length,32),bin,...chunks]));
    }

    const parents = new Map();
    function place(id, model, at=[0,0,0], angle=0, body, parent) {
        parents.set(id, {at,angle});
        let local = at;
        if(parent) {
            const base = parents.get(parent), s = Math.sin(base.angle), c = Math.cos(base.angle);
            const [x,y,z] = at.map((x,i)=>x-base.at[i]);
            local = [x*c-z*s,y,x*s+z*c];
            angle -= base.angle;
        }
        layout.push({id,model,parent,at:local,yaw:angle*180/Math.PI,body});
    }
    const box = (size, mode='fixed', kg, surface) => ({mode,size,kg,surface});
    const pot = {mode:'fixed',size:[.68,.78,.68],round:true};
    const seat = {mode:'slide',size:[1.04,.91,1.04],round:true,kg:32};
    const roots = new Set(g.scenes[0].nodes);
    function consume(ids) {
        for(const i of ids) if (!roots.delete(i)) throw Error('Missing or repeated node '+i);
    }
    // Scanned objects already use a local pivot. Put their model scale
    // beneath the unscaled rigid body. Both lounge chairs use the same file.
    function scan(id, asset, i, body, parent, pivot=[0,0,0]) {
        const n = g.nodes[i];
        const angle = 2*Math.atan2(n.rotation[1], n.rotation[3]);
        // A book scan may use the spine of the first book as its origin.
        const [x,y,z] = pivot.map((v,k)=>v*n.scale[k]);
        const c = Math.cos(angle), s = Math.sin(angle);
        const at = [x*c+z*s,y,z*c-x*s].map((v,k)=>v+n.translation[k]);
        place(id,asset,at,angle,body,parent);
        delete n.translation; delete n.rotation;
        if (n.scale[0]===n.scale[1] && n.scale[1]===n.scale[2]) {
            if(n.scale[0]!==1) layout.at(-1).scale=n.scale[0];
            delete n.scale;
        }
        if (!models.has(asset)) model(asset, room, [i], pivot);
        consume([i]);
    }
    scan('table','furniture/coffee-table',27,box([.94,.4641,1.64],'slide',24,true));
    const hardware = [129,131,132,134,142].map(i=>isolate(i,
        (x,y,z)=>x < -1.36 && x > -4.1 && z > -.65 && z < .65 && y < 2.1));
    part('workbench','furniture/desk',[138,139,140,141,...hardware],[-2.665,0,.025],0,
        box([2.37,.806,1.05],'slide',43,true));
    scan('lamp','props/lamp',1,box([.24,.805,.63]),'workbench');
    scan('office-chair','furniture/office-chair',21,{...seat,size:[.75,1.27,.75],kg:17});
    delete layout.at(-1).scale;
    scan('chair-a','furniture/armchair',23,seat);
    scan('chair-b','furniture/armchair',25,seat);
    scan('pendant','house/pendant',29);
    for(const [k,i] of [31,33,35].entries())scan('sconce-'+k,'house/sconce',i);
    scan('cabinet','furniture/cabinet',72,box([2.56,.715,.64],'slide',48,true));
    for (const [k,i] of [40,45,50,54,58,62,66].entries()) scan('plant-'+k,'props/plant-'+(k<3?'broad':'tall'),i,pot);
    const small = (size,kg) => box(size,'carry',kg);
    const round = (i,width,height,kg) => {
        const d = g.nodes[i].scale[0]*width;
        return {...small([d, height*g.nodes[i].scale[1], d],kg), round:true};
    };
    // Two separate notebooks were delivered as one scan.
    const closed = g.nodes.push({...g.nodes[4], children:[3]})-1;
    g.nodes[4].children=[2];
    roots.add(closed);
    scan('notebook','props/notebook',4,small([.300,.015,.164],.28),'workbench',[.0258,-.0021,0]);
    scan('notebook-closed','props/notebook-closed',closed,small([.140,.021,.164],.32),'workbench',[.342,-.0021,0]);
    scan('succulent','props/succulent',9,round(9,.17,.268,1.3),'workbench');
    scan('planter','props/succulent',14,round(14,.17,.268,.7),'table');
    scan('flowers','props/succulent',19,round(19,.17,.268,2.1),'cabinet');
    scan('books','props/books',93,small([.679,.292,.201],8.4),undefined,[.2564,0,.01945]);
    Object.assign(layout.at(-1), {at:[-4.30,2.0715,2.82], yaw:90});
    scan('vase-a','props/vase',116,round(116,.113,.415,.94),'cabinet');
    scan('vase-b','props/vase',118,round(118,.113,.415,.48),'cabinet');
    scan('vase-c','props/vase',120,round(120,.113,.415,.19),'table');
    function part(id, name, ids, origin, angle, body, parent) {
        consume(ids);
        model(name, room, ids, origin, angle);
        place(id,name,origin,angle,body,parent);
    }
    function isolate(i,test) {
        const id=separate(i,test); roots.add(id); return id;
    };
    const devices = [156,157,161].map(i=>isolate(i,(_x,_y,z)=>z<1.294));
    part('phone','props/phone',[155,162,164,165,166,...devices],[2.176,.4901,1.231],1.29,
        box([.075,.0103,.159],'carry',.184),'table');
    part('laptop','props/laptop',[154,156,157,158,159,160,161,163],[2.12,.4901,1.56],1.086,
        box([.382,.252,.32],'carry',1.72),'table');
    const pegs = isolate(177, x=>x<2);
    part('door','house/door',[176,177],[3.096,0,4.79],0,box([.166,2.32,1.30]));
    part('hall','house/hall',[178,179,180,pegs],[1.515,0,4.651],0,box([.51,3.33,1.578]));
    part('sandals','props/sandals',[186],[2.058,.0167,4.528]);
    part('bed','furniture/bed',[148,149,150,151,152,153],[-2.735,0,4.05],0,box([1.52,1.18,2.2]));
    part('windows','house/windows',[133,137,168,169]);
    part('deck','house/deck',[126,135,136,147,171]);
    part('entrance','house/entrance',[174,175,184,185]);
    part('rack','house/woodpile',[181,182,183]);
    part('roof','house/roof',[172,173]);
    part('rug','furniture/rug',[143,144],[2.82,0,1.25]);
    // Keep the board in the shell and only the movable set of encyclopedias.
    consume([114,122,124]);
    part('shell','house/shell',[...roots]);
    const forest = read('forest');
    const patches = {};
    for (const id of forest.g.scenes[0].nodes) {
        const m = forest.g.meshes[forest.g.nodes[id].mesh].name;
        const group = m.startsWith('Soil ') ? 'ground' :
            /^(Pine trunk|Boughs|Sapling|Leaves)/.test(m) ? 'trees' :
            /^(Windthrow|Heartwood)/.test(m) ? 'windthrow' :
            /^(Larch pavilion|Hip roof|Pendant and roof cap|Footings)/.test(m) ? 'pavilion' :
            /^(Flat irregular|Weathered stone|Gravel shoulder|Garden paths)/.test(m) ? 'paths' :
            /^(Fescue|Cornflowers|Wild rose)/.test(m) ? 'flowers' :
            /^(rock_|tree_stump)/.test(m) ? 'rocks' : 'understory';
        (patches[group] ??= []).push(id);
    }
    for (const [group,ids] of Object.entries(patches)) {
        model('nature/'+group,forest,ids);
        place('forest-'+group,'nature/'+group);
    }
    if (only && !models.has(only)) throw Error('Unknown module '+only);
    const line = v=>JSON.stringify(v,(_k,x)=>typeof x==='number'?+x.toFixed(7):x);
    if (!only && !fs.existsSync(path.join(out,'layout.json')))
        write('layout.json', Buffer.from('[\n  '+layout.map(line).join(',\n  ')+'\n]\n'));
    return {models:models.size, instances:layout.length};
}

if (typeof process !== 'undefined' && process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
    if (process.argv.length < 4) throw Error('Expected <generated> <destination> [model name]');
    console.log(exportWorld(...process.argv.slice(2)));
}
