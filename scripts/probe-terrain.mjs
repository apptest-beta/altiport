import fs from 'node:fs';
const out=process.argv[2];
const W='https://data.geopf.fr/wms-r/wms?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&STYLES=&CRS=EPSG:3857';
const merc=(la,lo)=>[lo*111319.49079327358, Math.log(Math.tan(Math.PI/4+la*Math.PI/360))*6378137];
const spots={courchevel:[45.3967,6.6347],annecy:[45.9290,6.0990],chamonix:[45.9237,6.8694]};
const jobs=[];
for(const [n,[la,lo]] of Object.entries(spots)){const [x,y]=merc(la,lo);const h=500;const bb=`${x-h},${y-h},${x+h},${y+h}`;
 jobs.push([`${n}_ortho.jpg`,`${W}&LAYERS=HR.ORTHOIMAGERY.ORTHOPHOTOS&FORMAT=image/jpeg&WIDTH=1000&HEIGHT=1000&BBOX=${bb}`]);
 for(const l of ['MNH','MNT','MNS']) jobs.push([`${n}_${l}.bil`,`${W}&LAYERS=IGNF_LIDAR-HD_${l}_ELEVATION.ELEVATIONGRIDCOVERAGE.LAMB93&FORMAT=image/x-bil;bits=32&WIDTH=500&HEIGHT=500&BBOX=${bb}`]);
 jobs.push([`${n}_alti.bil`,`${W}&LAYERS=ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES&FORMAT=image/x-bil;bits=32&WIDTH=500&HEIGHT=500&BBOX=${bb}`]);
 const d=.006; jobs.push([`${n}_bat.json`,`https://data.geopf.fr/wfs/ows?SERVICE=WFS&VERSION=2.0.0&REQUEST=GetFeature&TYPENAMES=BDTOPO_V3:batiment&OUTPUTFORMAT=application/json&COUNT=300&SRSNAME=EPSG:4326&BBOX=${la-d},${lo-d},${la+d},${lo+d},urn:ogc:def:crs:EPSG::4326`]);
}
await Promise.all(jobs.map(async([f,u])=>{const t=performance.now();try{const r=await fetch(u,{signal:AbortSignal.timeout(50000)});const b=Buffer.from(await r.arrayBuffer());fs.writeFileSync(out+'/'+f,b);let s='';
 if(f.endsWith('.bil')&&b.length===1e6){const a=new Float32Array(b.buffer,b.byteOffset,250000);let mn=1e9,mx=-1e9,bad=0;for(const v of a){if(v<-90||v>9000){bad++;continue}mn=Math.min(mn,v);mx=Math.max(mx,v)}s=`min ${mn.toFixed(1)} max ${mx.toFixed(1)} nodata ${(bad/2500).toFixed(1)}%`}
 else if(f.endsWith('.json')){const j=JSON.parse(b);s=`${j.features?.length} buildings `+JSON.stringify(j.features?.[0]?.properties).slice(0,500)}
 else if(!f.endsWith('.jpg'))s=b.toString('utf8',0,200);
 console.log(f,r.status,b.length,Math.round(performance.now()-t)+'ms',s)}catch(e){console.log(f,'ERR',e.message)}}));
