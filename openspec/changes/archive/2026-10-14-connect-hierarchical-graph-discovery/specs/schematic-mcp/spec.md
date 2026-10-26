## ADDED Requirements

### Requirement: Package-qualified semantic scope discovery
Natural-language search and scope resolution SHALL combine entity Name, Label, authored Markdown, and reachable package/process hierarchy evidence. A qualified package in the request SHALL distinguish otherwise similar service candidates; weak or ambiguous matches SHALL return bounded candidates without creating a plan. Results SHALL identify the matched modeled scope, status, evidence role, and deterministic human-readable root-to-scope breadcrumb. Breadcrumbs SHALL preserve shared-call-site alternatives with explicit bounded truncation. Lookup and traversal SHALL expose canonical `CONTAINS` and `REFERENCES` relationships and accept legacy `COMPOSES_TO` filters as reference aliases.

#### Scenario: Marketd service is requested by package
- **WHEN** “plan the implementation of the marketd service in the cybling.storage package” confidently matches a reachable eligible CMMN task within that package whose design is referenced downward
- **THEN** resolution selects that task, returns its readable package and process path, and exposes the referenced design for plan creation without requiring paths or IDs

#### Scenario: Service labels repeat across packages
- **WHEN** two reachable tasks share a service label and the request lacks enough package or description evidence
- **THEN** resolution returns deterministic candidates with distinguishing breadcrumbs and creates no plan

#### Scenario: Status prevents implementation
- **WHEN** the best matching service is `open` or `locked`
- **THEN** discovery can explain the match and graph path but does not authorize that entity as an implementation target

#### Scenario: Model reference is unresolved
- **WHEN** the authored reference cannot resolve to an existing diagram
- **THEN** the response identifies the authored owner and target through an actionable structural diagnostic rather than claiming a semantic search miss
