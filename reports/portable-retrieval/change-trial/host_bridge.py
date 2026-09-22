"""Trusted host selection only. Never delegates retrieval behavior to Python."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

def select_for_delivery(host,graph,focus,purpose='design',max_definitions=None):
    sys.path.insert(0,str(Path(host).resolve()))
    from intent.context_graph import validate
    from intent.query import select
    validate(graph)
    s=select(graph,focus,purpose,max_definitions)
    basis=next((n['data']['basis_id'] for n in graph['nodes'] if n['id']==graph['roots']['accepted_head']),None)
    value=dict(schema='intent-selected-context/1',graph_fingerprint=graph['fingerprint'],basis_id=basis,
               purpose=s['purpose'],focus=s['focus'],max_definitions=s['max_definitions'],scope=s['scope'],
               nodes=s['nodes'],edges=s['edges'],complete=s['complete'],frontier=s['frontier'])
    value['id']=hashlib.sha256(json.dumps(value,sort_keys=True,separators=(',',':'),ensure_ascii=True).encode()).hexdigest()
    return value

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--host',required=True);p.add_argument('--graph',required=True);p.add_argument('--focus',required=True,action='append');p.add_argument('--purpose',default='design');p.add_argument('--max-definitions',type=int);p.add_argument('--output',required=True)
    a=p.parse_args();v=select_for_delivery(a.host,json.loads(Path(a.graph).read_text()),a.focus,a.purpose,a.max_definitions)
    Path(a.output).write_text(json.dumps(v,ensure_ascii=True,indent=2)+'\n')
