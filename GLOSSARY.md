# AppIntel

The language of the Application Intelligence Engine: what it knows about an application, how that knowledge is versioned, and where it comes from.

## Knowledge and versioning

**Application Knowledge Model**:
AppIntel's own record of one application: its entities, the claims about them, and the evidence behind each claim, at every analysed commit.
_Avoid_: knowledge graph (as a name for the whole model), AKG

**Claim**:
A single statement about the application (a relation between two entities, or an attribute of one), carrying an epistemic status and traced to evidence.
_Avoid_: fact, finding (unless the status is verified)

**Unit**:
The smallest piece of the application that AppIntel analyses and versions as a whole, such as a source file or a derived flow.
_Avoid_: module, component

**Unit version**:
One immutable analysis of a unit's content; every claim belongs to exactly one unit version.

**Manifest**:
The set of unit versions that makes up the application at one commit.
_Avoid_: snapshot table, file list

**Snapshot**:
The application as AppIntel knows it at one commit per repository, read through the manifests.

**Graph projection**:
A rebuildable, in-memory copy of one snapshot's relations, used only to answer graph questions and never written to directly.
_Avoid_: graph database, second store

**Code graph**:
The syntax, call and data-dependence graph that an analysis engine builds and keeps in its own artifact; distinct from the Application Knowledge Model.
_Avoid_: CPG (except when referring to Joern's specifically)
