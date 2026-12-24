export const ZH_GROUPS = {
  // Custom proxy groups (CRUD in Subscription Pool & Workbench Asset Drawer)
  customGroupSectionTitle: '自定义代理组',
  customGroupSectionDesc:
    '将固定出口与普通节点组合为负载均衡或故障转移代理组，供分流声明直接绑定。',
  customGroupNewBtn: '新建代理组',
  customGroupEditBtn: '编辑',
  customGroupDeleteBtn: '删除',
  customGroupEmpty: '暂无自定义代理组，点击上方“新建代理组”创建。',
  customGroupDialogCreateTitle: '新建自定义代理组',
  customGroupDialogEditTitle: '编辑自定义代理组',
  customGroupNameLabel: '代理组名称',
  customGroupNamePlaceholder: '例如：AI 专用故障转移组',
  customGroupTypeLabel: '调度策略类型',
  customGroupTypeUrlTest: '自动测速优选 (url-test)',
  customGroupTypeFallback: '按序故障转移 (fallback)',
  customGroupTypeSelect: '手动切换选择 (select)',
  customGroupTypeLoadBalance: '负载均衡 (load-balance)',
  customGroupExitsLabel: '包含固定出口',
  customGroupNodesLabel: '包含可用普通节点',
  customGroupMembersSuffix: ' 个成员',
  customGroupExitsSuffix: ' 个出口',
  customGroupSaveBtn: '保存代理组',
  customGroupSelectAll: '全选',
  customGroupDeselectAll: '全不选',
  customGroupNeedName: '请输入代理组名称',
  customGroupNeedMember: '请至少选择一个固定出口或普通节点',
  customGroupSavedToast: '自定义代理组已更新',

  // Claim target options for Proxy Groups
  routingTargetCustomGroupPrefix: '自定义代理组 · ',
  routingTargetSourceGroupPrefix: '订阅代理组 · ',

  // Subscription import / node removal & restore manager
  subNodesManageBtn: '管理 / 恢复节点',
  subNodesActiveLabel: '保留 ',
  subNodesRemovedLabel: ' 个 · 已移除 ',
  subNodesCountUnit: ' 个',
  subNodesDialogImportTitle: '确认导入节点保留清单',
  subNodesDialogManageTitle: '管理与恢复订阅节点',
  subNodesDialogImportDesc:
    '可选择要保留的订阅节点；被移除的节点不会出现在首页与代理组列表中，可随时在此恢复。',
  subNodesDialogManageDesc:
    '管理订阅节点的保留状态；被移除的节点将隐藏，可在此随时恢复。',
  subNodesSearchPlaceholder: '按节点名称或域名筛选...',
  subNodesKeepStatus: '已保留',
  subNodesRemovedStatus: '已移除',
  subNodesRemoveAction: '移除',
  subNodesRestoreAction: '恢复',
  subNodesRemoveAllVisible: '移除当前列表',
  subNodesRestoreAllVisible: '恢复全部已移除',
  subNodesDoneBtn: '保存清单',
  subNodesSavedToast: '订阅节点保留清单已更新',
} as const
