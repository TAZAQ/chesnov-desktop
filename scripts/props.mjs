// node scripts/props.mjs <original main assets/world/props> [output folder]
// Requires meshoptimizer 1.3.0. These three static scans use uncompressed
// buffers, uniform scales, translations and external textures.
import assert from 'node:assert/strict';
import {readFileSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {MeshoptSimplifier as simplify} from 'meshoptimizer/simplifier';

await simplify.ready;
const [, , source, target = 'assets/world/props'] = process.argv;
assert(source && resolve(source) !== resolve(target), 'Supply a separate source directory');

// The pebble scan includes 132 triangles collapsed to a single point below
// the pot. Page corners can also become collinear during reduction.
function triangles(pos, indices) {
    const valid = [];
    for (let i = 0; i < indices.length; i += 3) {
        const a = 3*indices[i], b = 3*indices[i+1], c = 3*indices[i+2];
        const x = pos[b]-pos[a], y = pos[b+1]-pos[a+1], z = pos[b+2]-pos[a+2];
        const u = pos[c]-pos[a], v = pos[c+1]-pos[a+1], w = pos[c+2]-pos[a+2];
        if (x*v !== y*u || y*w !== z*v || z*u !== x*w) {
            valid.push(indices[i], indices[i+1], indices[i+2]);
        }
    }
    return new Uint32Array(valid);
}

// Simplify before merging book volumes or the parts of a pot. Preserve
// the visible bounds of each individual piece.
function reduce(name, xyz, normal, uv, indices) {
    const book = name.startsWith('book_');
    const soil = /_(dirt|pebbles)$/.test(name);
    const error = book ? .00012 : soil ? .0024 : .00075;
    const nw = book ? .04 : soil ? .025 : .08;
    const tw = book ? .22 : soil ? .05 : .42;
    const count = xyz.length / 3;
    const attrs = new Float32Array(count * 5);
    const lock = new Uint8Array(count);
    const flags = ['ErrorAbsolute', 'LockBorder', 'PreserveFolds'];
    const valid = triangles(xyz, indices);
    if (name.endsWith('_paper')) {
        // Pages have a separate normal on almost every face. Collapse those
        // duplicates while still protecting seams in the print texture.
        flags.push('Permissive');
        const shared = simplify.generatePositionRemap(xyz, 3);
        for (let i = 0; i < count; ++i) {
            const j = shared[i];
            if (uv[i*2] !== uv[j*2] || uv[i*2+1] !== uv[j*2+1]) lock[j] = 2;
        }
        for (let i = 0; i < count; ++i) lock[i] = lock[shared[i]];
    }
    for (let i = 0; i < count; ++i) {
        attrs.set(normal.subarray(i*3, i*3+3), i*5);
        attrs.set(uv.subarray(i*2, i*2+2), i*5+3);
    }
    const lo = Array(3).fill(valid[0]), hi = lo.slice();
    for (const i of valid) {
        for (let k = 0; k < 3; ++k) {
            if (xyz[i*3+k] < xyz[lo[k]*3+k]) lo[k] = i;
            if (xyz[i*3+k] > xyz[hi[k]*3+k]) hi[k] = i;
        }
    }
    for (const i of [...lo, ...hi]) lock[i] = 1;
    const [output, result] = simplify.simplifyWithAttributes(
        valid, xyz, 3, attrs, 5, [nw, nw, nw, tw, tw], lock, 0, error, flags);
    const faces = triangles(xyz, output);
    assert(faces.length > 0 && result <= error);
    for (let k = 0; k < 3; ++k) {
        for (const i of [lo[k], hi[k]]) assert(faces.some(j => xyz[j*3+k] === xyz[i*3+k]), name);
    }
    return faces;
}

function rebuild(file) {
    const data = readFileSync(join(source, file));
    const end = 20 + data.readUInt32LE(12);
    const doc = JSON.parse(data.toString('utf8', 20, end));
    const binary = data.byteOffset + end + 8;
    const sizes = {SCALAR: 1, VEC2: 2, VEC3: 3};
    function read(id) {
        const a = doc.accessors[id], v = doc.bufferViews[a.bufferView];
        assert(!v.byteStride && !a.sparse && v.buffer === 0);
        const Type = {5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array}[a.componentType];
        return new Type(data.buffer, binary + v.byteOffset + (a.byteOffset || 0), a.count * sizes[a.type]);
    }

    const root = doc.nodes[doc.scenes[0].nodes[0]];
    const group = root.name === 'Local frame' ? doc.nodes[root.children[0]] : root;
    const batches = doc.materials.map(() => ({pos: [], norm: [], uv: [], idx: []}));
    let before = 0;
    for (const id of group.children) {
        const node = doc.nodes[id];
        const at = node.translation || [0, 0, 0], scale = node.scale || [1, 1, 1];
        assert(!node.rotation && !node.matrix && scale.every(s => s === scale[0] && s > 0));
        for (const p of doc.meshes[node.mesh].primitives) {
            const a = p.attributes;
            const pos = read(a.POSITION).map((v, i) => at[i%3] + v * scale[i%3]);
            const norm = read(a.NORMAL), uv = read(a.TEXCOORD_0);
            const indices = read(p.indices);
            before += indices.length;
            const name = file === 'books.glb' ? doc.materials[p.material].name : node.name;
            const faces = reduce(name, pos, norm, uv, indices);
            const batch = batches[p.material];
            const remap = new Map();
            for (const i of faces) {
                if (!remap.has(i)) {
                    remap.set(i, batch.pos.length / 3);
                    for (let k = 0; k < 3; ++k) {
                        batch.pos.push(pos[i*3+k]);
                        batch.norm.push(norm[i*3+k]);
                    }
                    batch.uv.push(uv[i*2], uv[i*2+1]);
                }
                batch.idx.push(remap.get(i));
            }
        }
    }

    doc.asset.generator = 'Chesnov props';
    doc.accessors = [];
    doc.bufferViews = [];
    const chunks = [];
    let offset = 0;
    function store(values, type) {
        const index = doc.accessors.length;
        const scalar = type === 'SCALAR';
        const array = scalar ? new Uint16Array(values) : new Float32Array(values);
        const entry = {bufferView: index, componentType: scalar ? 5123 : 5126,
            count: values.length / sizes[type], type};
        if (type === 'VEC3') {
            entry.min = [Infinity, Infinity, Infinity];
            entry.max = [-Infinity, -Infinity, -Infinity];
            array.forEach((v, i) => {
                entry.min[i%3] = Math.min(entry.min[i%3], v);
                entry.max[i%3] = Math.max(entry.max[i%3], v);
            });
        }
        const bytes = Buffer.from(array.buffer);
        doc.accessors.push(entry);
        doc.bufferViews.push({buffer: 0, byteLength: bytes.length, byteOffset: offset});
        const pad = Buffer.alloc((-bytes.length) & 3);
        chunks.push(bytes, pad);
        offset += bytes.length + pad.length;
        return index;
    }
    const primitives = batches.map(({pos, norm, uv, idx}, material) => {
        assert(pos.length < 65535*3 && pos.length === norm.length && pos.length*2 === uv.length*3);
        return {material, indices: store(idx, 'SCALAR'), attributes: {
            POSITION: store(pos, 'VEC3'), NORMAL: store(norm, 'VEC3'), TEXCOORD_0: store(uv, 'VEC2')}};
    });
    doc.meshes = [{name: group.name, primitives}];
    doc.nodes = [{name: group.name, mesh: 0, translation: root.translation}];
    doc.scenes = [{nodes: [0]}];
    doc.buffers = [{byteLength: offset}];
    const json = Buffer.from(JSON.stringify(doc));
    const pad = Buffer.alloc((-json.length) & 3, 32);
    const length = json.length + pad.length;
    const header = [0x46546c67, 2, 28 + length + offset, length, 0x4e4f534a];
    const words = numbers => Buffer.from(new Uint32Array(numbers).buffer);
    const glb = Buffer.concat([words(header), json, pad, words([offset, 0x004e4942]), ...chunks]);
    const after = batches.reduce((n, batch) => n + batch.idx.length, 0);
    assert(after < before && glb.length < data.length);
    writeFileSync(join(target, file), glb);
    console.log(file, before/3, '->', after/3, 'triangles,', data.length, '->', glb.length, 'bytes');
}

for (const file of ['plant-broad.glb', 'plant-tall.glb', 'books.glb']) rebuild(file);
