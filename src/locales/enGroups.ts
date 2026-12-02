export const EN_GROUPS = {
  // Custom proxy groups (CRUD in Subscription Pool & Workbench Asset Drawer)
  customGroupSectionTitle: 'Custom Proxy Groups',
  customGroupSectionDesc:
    'Combine fixed exits and regular nodes into url-test, fallback, select, or load-balance groups for routing claims.',
  customGroupNewBtn: 'New Proxy Group',
  customGroupEditBtn: 'Edit',
  customGroupDeleteBtn: 'Delete',
  customGroupEmpty:
    'No custom proxy groups yet. Click "New Proxy Group" above to create one.',
  customGroupDialogCreateTitle: 'Create Custom Proxy Group',
  customGroupDialogEditTitle: 'Edit Custom Proxy Group',
  customGroupNameLabel: 'Group Name',
  customGroupNamePlaceholder: 'e.g. AI Fallback Group',
  customGroupTypeLabel: 'Scheduling Strategy',
  customGroupTypeUrlTest: 'Auto Fastest (url-test)',
  customGroupTypeFallback: 'Ordered Failover (fallback)',
  customGroupTypeSelect: 'Manual Selector (select)',
  customGroupTypeLoadBalance: 'Load Balance (load-balance)',
  customGroupExitsLabel: 'Included Fixed Exits',
  customGroupNodesLabel: 'Included Available Nodes',
  customGroupMembersSuffix: ' members',
  customGroupExitsSuffix: ' exits',
  customGroupSaveBtn: 'Save Group',
  customGroupNeedName: 'Please enter a proxy group name',
  customGroupNeedMember: 'Select at least one fixed exit or regular node',
  customGroupSavedToast: 'Custom proxy groups updated',

  // Claim target options for Proxy Groups
  routingTargetCustomGroupPrefix: 'Custom Group · ',
  routingTargetSourceGroupPrefix: 'Sub Group · ',

  // Subscription import / node removal & restore manager
  subNodesManageBtn: 'Manage / Restore Nodes',
  subNodesActiveLabel: 'Active ',
  subNodesRemovedLabel: ' · Removed ',
  subNodesCountUnit: '',
  subNodesDialogImportTitle: 'Review Imported Nodes',
  subNodesDialogManageTitle: 'Manage & Restore Subscription Nodes',
  subNodesDialogImportDesc:
    'All parsed nodes (including info rows) are preserved. Nodes removed here are hidden from Home, Workbench Asset Pool, and new custom proxy groups (existing groups and placed packages stay unchanged), and can only be restored here.',
  subNodesDialogManageDesc:
    'Choose which subscription nodes to keep or remove. Removed nodes are hidden from Home, Workbench Asset Pool, and new custom groups until restored here.',
  subNodesSearchPlaceholder: 'Filter by node name or server...',
  subNodesKeepStatus: 'Kept',
  subNodesRemovedStatus: 'Removed',
  subNodesRemoveAction: 'Remove',
  subNodesRestoreAction: 'Restore',
  subNodesRemoveAllVisible: 'Remove Visible',
  subNodesRestoreAllVisible: 'Restore All Removed',
  subNodesDoneBtn: 'Apply List',
  subNodesSavedToast: 'Subscription node retention list updated',
} as const
