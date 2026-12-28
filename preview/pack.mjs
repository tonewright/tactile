// SPDX-License-Identifier: GPL-3.0-or-later
// Repack the seven channels sampled by Knit Studio without changing any samples.
// Optional build tool. Install sharp beside this script or under the working directory.
import { createRequire } from "node:module";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
const sharp = createRequire(import.meta.url)("sharp");
const [input, output] = process.argv.slice(2);
if (!input || !output) throw Error("Usage: node preview/pack.mjs swatches.json output-directory");
const config = JSON.parse(await readFile(input, "utf8"));
const source = name => resolve(dirname(input), name);
await mkdir(output, {recursive:true});

async function encode(name, pixels, width, height, channels) {
  const packed = await sharp(pixels, {raw:{width,height,channels}})
    .webp({lossless:true, effort:4}).toBuffer();
  const actual = await sharp(packed).raw().toBuffer();
  if (!actual.equals(pixels)) throw Error("Pixel mismatch in " + name);
  await writeFile(join(output,name), packed);
  console.log(name, width, height, packed.length, "verified");
  return name;
}

const materials = [];
for (const [i, style] of config.materials.entries()) {
  const [thread, coverage, relief] = await Promise.all(["thread","coverage","relief"].map(
    key => sharp(source(style[key])).ensureAlpha().raw().toBuffer({resolveWithObject:true})));
  const {width,height} = thread.info;
  for (const {info} of [thread,coverage,relief])
    if (info.width !== width || info.height !== height || info.channels !== 4)
      throw Error("Expected matching material maps");
  const yarn = thread.data;
  const detail = Buffer.allocUnsafe(width*height*3);
  for (let a=0,b=0;a<yarn.length;a+=4,b+=3) {
    yarn[a+3]=relief.data[a+3];
    detail[b]=relief.data[a];
    detail[b+1]=relief.data[a+1];
    detail[b+2]=coverage.data[a+3];
  }
  const maps = [
    await encode("yarn-"+i+".webp",yarn,width,height,4),
    await encode("knit-"+i+".webp",detail,width,height,3),
  ];
  materials.push({name:style.name,knit:style.knit,maps});
}
await writeFile(join(output,"packed.json"), JSON.stringify({surfaces:config.surfaces.map(source),materials,packed:true}));
