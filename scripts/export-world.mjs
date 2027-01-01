// Recover furniture and props from the original studio.glb.
// node scripts/export-world.mjs <generated> <destination> [model name]
// World transforms belong to assets/world/layout.json.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';

export function exportWorld(source, out, only) {
    const models = new Set(), textures = new Map();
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

    // The layout already supplies translations, yaw and uniform scale.
    // Use the first instance of each scan and retain the original local pivot.
    function scan(name, i, pivot) {
        const node = g.nodes[i];
        delete node.translation;
        delete node.rotation;
        if (node.scale?.every(s => s === node.scale[0])) delete node.scale;
        model(name, room, [i], pivot);
    }
    scan('furniture/coffee-table', 27);
    const hardware = [129,131,132,134,142].map(i=>separate(i,
        (x,y,z)=>x < -1.36 && x > -4.1 && z > -.65 && z < .65 && y < 2.1));
    model('furniture/desk', room, [138,139,140,141,...hardware], [-2.665,0,.025]);
    scan('props/lamp', 1);
    scan('furniture/office-chair', 21);
    scan('furniture/armchair', 23);
    scan('house/pendant', 29);
    scan('furniture/cabinet', 72);
    scan('props/plant-broad', 40);
    scan('props/plant-tall', 54);

    // Two separate notebooks were delivered as one scan.
    const closed = g.nodes.push({...g.nodes[4], children:[3]}) - 1;
    g.nodes[4].children = [2];
    scan('props/notebook', 4, [.0258,-.0021,0]);
    scan('props/notebook-closed', closed, [.342,-.0021,0]);
    scan('props/succulent', 9);
    scan('props/books', 93, [.2564,0,.01945]);
    scan('props/vase', 116);

    // Retain these origins to centre each mesh at its contact point.
    const devices = [156,157,161].map(i=>separate(i, (_x,_y,z)=>z<1.294));
    model('props/phone', room, [155,162,164,165,166,...devices], [2.176,.4901,1.231], 1.29);
    model('props/laptop', room, [154,156,157,158,159,160,161,163], [2.12,.4901,1.56], 1.086);
    model('props/sandals', room, [186], [2.058,.0167,4.528]);
    model('furniture/bed', room, [148,149,150,151,152,153], [-2.735,0,4.05]);
    model('furniture/rug', room, [143,144], [2.82,0,1.25]);
    if (only && !models.has(only)) throw Error('Unknown module '+only);
    return {models:models.size};
}

if (typeof process !== 'undefined' && process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
    if (process.argv.length < 4) throw Error('Expected <generated> <destination> [model name]');
    console.log(exportWorld(...process.argv.slice(2)));
}
