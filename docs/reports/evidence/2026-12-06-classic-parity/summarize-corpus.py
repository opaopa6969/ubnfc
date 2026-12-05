import pathlib,json,os,hashlib
root=pathlib.Path(os.environ['BANTO_WORK']); dest=pathlib.Path('docs/reports/evidence/2026-12-06-classic-parity')
for name in ['java','rust']:
 p=root/'logs'/('corpus-'+name+'.json')
 if not p.exists():continue
 raw=p.read_bytes();r=json.loads(raw)
 out={k:r[k] for k in ['backend','generator_sha256','front_sha256','jobs','corpus_files','grammar_variants','unique_builds','source_cases','totals','families','kinds','refusals','missing_observations']}
 out['classic_commit']='d3ea73e8cfa440df8bdbb70abb29e06259435ba2';out['full_report_sha256']=hashlib.sha256(raw).hexdigest()
 if 'rust_build' in r:out['rust_build']=r['rust_build']
 out['cases']=[{k:x[k] for k in ['corpus','case_id','variant','outcome','known_divergences','differences','missing']} for x in r['cases']]
 (dest/('corpus-'+name+'.json')).write_text(json.dumps(out,ensure_ascii=False,indent=2)+'\n')
 print(name,r['totals'])
