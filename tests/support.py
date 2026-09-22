import copy
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from intent.allium import lower,tool
from intent.frontend import to_linked
from intent.catalog import read_json
from intent.verification import load_manifest,verify,requirements
from intent.service import write_json
from intent import git_registry as gitstore

ROOT=Path(__file__).resolve().parents[1]
SELECTIONS={'billing.goal.issue':'billing.refinement.issue','arithmetic.goal.exact':'arithmetic.refinement.sum'}

class Fixture(unittest.TestCase):
    @classmethod
    def setUpClass(cls):cls.binary,_=tool()

    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory(prefix='allium-pipeline-test-');self.addCleanup(self.tmp.cleanup)
        self.path=Path(self.tmp.name).resolve();self.project=self.path/'project'
        shutil.copytree(ROOT/'examples/billing',self.project,ignore=shutil.ignore_patterns('__pycache__'))
        self.config=self.project/'project.json';self.manifest=self.project/'targets.json'

    def bundle(self,run=True):
        graph=to_linked(lower(self.config,self.binary));targets=load_manifest(self.manifest,graph)
        return graph,targets,verify(graph,targets) if run else None

    def edit(self,path,old,new):
        p=self.project/path;s=p.read_text();self.assertIn(old,s);p.write_text(s.replace(old,new))

    def mutate_manifest(self,fn):
        data=read_json(self.manifest);fn(data);write_json(self.manifest,data)

    def repin_reviewed_tests(self):
        graph=to_linked(lower(self.config,self.binary));nodes={n['id']:n for n in graph['nodes']};rs=requirements(graph)
        data=read_json(self.manifest)
        for t in data['targets']:
            for c in t['checks']:
                c['against']=nodes[c['intent_id']]['closure_hash']
                c['covers']=[r['id'] for r in rs[c['intent_id']]]
        write_json(self.manifest,data)

    def git(self,*args):
        return subprocess.check_output(['git','-C',str(self.project),*args],stderr=subprocess.STDOUT,text=True).strip()

    def init_repo(self,sha256=False):
        self.git('init','-q',*(['--object-format=sha256'] if sha256 else []))
        self.git('config','user.name','Fictional Reviewer');self.git('config','user.email','fictional@example.invalid')
        self.commit('Initial Allium fixture')
        return gitstore.initialize(self.project,'HEAD','project.json','targets.json','billing',list(SELECTIONS),['python','javascript'])

    def commit(self,message='Fixture change'):
        self.git('add','.');self.git('commit','-qm',message)

    def attempt(self,kind='policy'):
        return gitstore.prepare(self.project,'HEAD',SELECTIONS,kind)

    def accept(self):
        attempt=self.attempt();evidence=gitstore.verify_candidate(self.project,'HEAD')
        result=gitstore.adopt(self.project,attempt,evidence,'Accept fictional policy')
        self.assertEqual(result['adoption'],'adopted',result.get('blockers'))
        return attempt,evidence,result

    def cli(self,*args,code=0):
        r=subprocess.run([sys.executable,'-m','intent',*map(str,args)],cwd=ROOT,env={**os.environ,'INTENT_ALLIUM':str(self.binary)},capture_output=True,text=True)
        self.assertEqual(r.returncode,code,r.stderr+r.stdout[:700]);return r
