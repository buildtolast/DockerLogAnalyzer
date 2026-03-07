# TODO

## Future Enhancements

### WebSocket-driven Queries Tab
Replace GET polling on the Queries tab with WebSocket push updates for instant responsiveness:
- Add `QueryShapesUpdate` variant to `WsMessage` in the analytics worker
- Broadcast query shape aggregations alongside analytics snapshots every poll interval
- Frontend caches latest shapes in state, renders instantly on tab switch
- Keep REST endpoints as fallback for initial load
- Consider client-side subscription (`{"subscribe": "queries"}`) to avoid broadcasting when no one is on the Queries tab
